use crate::exchange::{Body, Outbound, Response};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use courierust::{
    courierust_h1 as h1,
    courierust_http::{Method, Version},
};
use std::{
    io::BufRead,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use url::Url;

mod socket;

#[derive(Clone)]
pub(crate) struct ForwardClient {
    idle: Arc<Mutex<Vec<socket::Connection>>>,
    bypass: Option<Vec<String>>,
    deadline: Option<Duration>,
    public: bool,
    workers: Arc<Semaphore>,
    #[cfg(test)]
    resolver: Option<Arc<Resolver>>,
    #[cfg(test)]
    certificate: Option<Vec<u8>>,
}
#[cfg(test)]
type Resolver = dyn Fn(&str, u16) -> SocketAddr + Send + Sync;

impl ForwardClient {
    pub(crate) fn new() -> Self {
        Self::configured(None)
    }
    pub(crate) fn directory(deadline: Duration) -> Self {
        Self::configured(Some(deadline))
    }
    pub(crate) fn public_web() -> Self {
        Self {
            public: true,
            bypass: None,
            ..Self::directory(Duration::from_secs(30))
        }
    }
    pub(crate) fn public_ip(ip: std::net::IpAddr) -> bool {
        socket::public_ip(ip)
    }

    /// Check a literal address or a reserved DNS suffix without resolving it.
    pub(crate) fn public_host(url: &Url) -> bool {
        match url.host() {
            Some(url::Host::Domain(host)) => {
                let name = host.trim_end_matches('.');
                name.contains('.')
                    && name != "home.arpa"
                    && ![".localhost", ".local", ".internal", ".home.arpa", ".onion"]
                        .iter()
                        .any(|suffix| name.ends_with(suffix))
            }
            Some(url::Host::Ipv4(ip)) => Self::public_ip(ip.into()),
            Some(url::Host::Ipv6(ip)) => Self::public_ip(ip.into()),
            None => false,
        }
    }

    fn configured(deadline: Option<Duration>) -> Self {
        Self {
            idle: Default::default(),
            bypass: Some(Self::environment_bypass()),
            deadline,
            public: false,
            workers: Arc::new(Semaphore::new(crate::gateway::MAX_IN_FLIGHT)),
            #[cfg(test)]
            resolver: None,
            #[cfg(test)]
            certificate: None,
        }
    }
    pub(crate) fn environment_bypass() -> Vec<String> {
        super::no_proxy_from_env()
    }
    #[cfg(test)]
    pub(crate) fn with_resolver(
        bypass: Option<Vec<String>>,
        certificate: Option<&[u8]>,
        resolver: impl Fn(&str, u16) -> SocketAddr + Send + Sync + 'static,
    ) -> Self {
        Self {
            bypass,
            resolver: Some(Arc::new(resolver)),
            certificate: certificate.map(Vec::from),
            ..Self::new()
        }
    }
    pub(crate) async fn send(&self, request: Outbound) -> Result<Response> {
        self.send_on(request, self.workers.clone().acquire_owned().await?, None)
            .await
    }

    pub(crate) async fn send_with_read_timeout(
        &self,
        request: Outbound,
        timeout: Duration,
    ) -> Result<Response> {
        self.send_on(
            request,
            self.workers.clone().acquire_owned().await?,
            Some(timeout),
        )
        .await
    }

    /// Duplex protocols can keep a response open while sending a reply on a
    /// second connection. Their worker limits must allow both legs to run.
    pub(crate) async fn send_on(
        &self,
        request: Outbound,
        worker_slot: OwnedSemaphorePermit,
        read_timeout: Option<Duration>,
    ) -> Result<Response> {
        self.send_checked(request, worker_slot, read_timeout, || Ok(()))
            .await
    }

    /// A blocking worker can start well after its permit was acquired. Check
    /// revocable credentials on that worker immediately before submission.
    pub(crate) async fn send_checked(
        &self,
        request: Outbound,
        worker_slot: OwnedSemaphorePermit,
        read_timeout: Option<Duration>,
        check: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<Response> {
        crabforge_io::check_request_privacy()?;
        let deadline = self.deadline.map(|d| tokio::time::Instant::now() + d);
        let proxy = self
            .bypass
            .as_ref()
            .filter(|rules| !socket::bypassed(rules, &request.url))
            .and_then(|_| super::proxy_url(&request.url))
            .map(|v| Url::parse(&v))
            .transpose()?;
        let endpoint = proxy.as_ref().unwrap_or(&request.url);
        let addresses = until(deadline, socket::resolve(self, endpoint)).await??;
        let current = CancellationToken::new();
        let cancel = current.clone().drop_guard();
        let client = self.clone();
        let (head_tx, head_rx) = oneshot::channel();
        let (body_tx, mut body_rx) = mpsc::channel(1);
        let worker = tokio::task::spawn_blocking(move || -> Result<()> {
            let _slot = worker_slot;
            if head_tx.is_closed() {
                return Ok(());
            }
            let Outbound { url, mut request } = request;
            let mut conn = socket::open(
                &client,
                &url,
                proxy.as_ref(),
                &addresses,
                &current,
                read_timeout,
            )?;
            let length: usize = request.body.iter().map(Bytes::len).sum();
            let headers = &mut request.headers;
            ensure!(
                !headers.contains_key("transfer-encoding"),
                "unexpected upstream transfer encoding"
            );
            headers.remove("proxy-authorization");
            headers.insert(
                "host".into(),
                url[url::Position::BeforeHost..url::Position::AfterPort]
                    .to_owned()
                    .into(),
            );
            if length != 0
                || !matches!(request.method, Method::GET | Method::DELETE | Method::HEAD)
                || headers.contains_key("content-length")
            {
                headers.insert("content-length".into(), length.to_string().into());
            }
            if let Some(proxy) = &proxy
                && url.scheme() == "http"
            {
                request.uri = url.as_str().parse()?;
                socket::authenticate(proxy, headers)?;
            }
            let mut buf = Vec::new();
            h1::write_request_head(
                &mut buf,
                &request.method,
                &request.uri,
                Version::HTTP_11,
                headers,
            )?;
            check()?;
            if head_tx.is_closed() {
                return Ok(());
            }
            conn.stream.write_all(&buf)?;
            for segment in request.body {
                conn.stream.write_all(&segment)?;
            }
            conn.stream.flush()?;
            let (response, mut input) =
                crabforge_io::stream::receive(&mut *conn.stream, &request.method)?;
            let reuse = !h1::wants_close(headers)
                && h1::keep_alive_requested(response.version, &response.headers);
            if head_tx.send(response).is_err() {
                return Ok(());
            }
            loop {
                let data = input.fill_buf()?;
                if data.is_empty() {
                    break;
                }
                let n = data.len();
                if body_tx.blocking_send(Bytes::copy_from_slice(data)).is_err() {
                    return Ok(());
                }
                input.consume(n);
            }
            if reuse && input.complete() && !body_tx.is_closed() && !current.is_cancelled() {
                let mut pool = client.idle.lock().unwrap();
                if pool.len() < 32 {
                    conn.used = std::time::Instant::now();
                    pool.push(conn);
                }
            }
            Ok(())
        });
        let head = match until(deadline, head_rx).await? {
            Ok(head) => head,
            Err(_) => {
                worker.await??;
                anyhow::bail!("upstream closed before sending headers")
            }
        };
        let stream = async_stream::try_stream! {
            let _interrupt = cancel;
            while let Some(data) = until(deadline, body_rx.recv()).await? {
                yield data;
            }
            worker.await.context("upstream reader stopped")??;
        };
        let stream = futures_util::StreamExt::map(stream, |chunk: Result<Bytes>| chunk);
        Ok(Response::from_wire(
            head.with_body(Body::from_stream(stream)),
        ))
    }
}

async fn until<F: Future>(deadline: Option<tokio::time::Instant>, future: F) -> Result<F::Output> {
    match deadline {
        Some(at) => tokio::time::timeout_at(at, future)
            .await
            .map_err(|_| courierust::Error::timeout("upstream deadline expired").into()),
        None => Ok(future.await),
    }
}
