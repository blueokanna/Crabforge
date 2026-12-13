use super::*;
use courierust::{
    courierust_http::HeaderMap,
    courierust_io::{BufReader, Read, Write},
    courierust_tls::{ClientConfig, TlsConnector},
};
use std::{io, time::Instant};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub(super) trait Transport: Read + Write + Send {}
impl<T: Read + Write + Send> Transport for T {}

pub(super) struct Connection {
    origin: url::Origin,
    proxy: Option<Url>,
    channel: Channel,
    peer: SocketAddr,
    pub stream: Box<dyn Transport>,
    pub used: Instant,
}

pub(super) fn bypassed(rules: &[String], url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    rules.iter().any(|rule| {
        let rule = rule.trim().to_ascii_lowercase();
        if rule == "*" {
            return true;
        }
        if let Ok(net) = rule.parse::<ipnet::IpNet>() {
            return host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| net.contains(&ip));
        }
        let mut name = rule.as_str();
        if let Some((base, port)) = name.rsplit_once(':')
            && (!base.contains(':') || base.ends_with(']'))
            && let Ok(port) = port.parse::<u16>()
        {
            if url.port_or_known_default() != Some(port) {
                return false;
            }
            name = base;
        }
        let name = name
            .trim_start_matches("*.")
            .trim_start_matches('.')
            .trim_matches(['[', ']']);
        !name.is_empty()
            && (host == name || host.strip_suffix(name).is_some_and(|p| p.ends_with('.')))
    })
}

pub(super) async fn resolve(client: &ForwardClient, url: &Url) -> Result<Vec<SocketAddr>> {
    let host = url
        .host_str()
        .context("missing upstream hostname")?
        .trim_matches(['[', ']']);
    let port = url
        .port_or_known_default()
        .context("missing upstream port")?;
    #[cfg(test)]
    if let Some(resolve) = &client.resolver {
        return Ok(vec![resolve(host, port)]);
    }
    let addresses: Vec<_> = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::net::lookup_host((host, port)),
    )
    .await??
    .collect();
    ensure!(
        !addresses.is_empty()
            && (!client.public || (ForwardClient::public_host(url) && all_public(&addresses))),
        "invalid upstream address"
    );
    Ok(addresses)
}

pub(super) fn authenticate(proxy: &Url, headers: &mut HeaderMap) -> Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use percent_encoding::percent_decode_str;
    if !proxy.username().is_empty() || proxy.password().is_some() {
        let user = percent_decode_str(proxy.username()).decode_utf8()?;
        let password = percent_decode_str(proxy.password().unwrap_or_default()).decode_utf8()?;
        headers.insert(
            "proxy-authorization".into(),
            format!("Basic {}", STANDARD.encode(format!("{user}:{password}"))).into(),
        );
    }
    Ok(())
}

pub(super) fn open(
    client: &ForwardClient,
    url: &Url,
    proxy: Option<&Url>,
    addresses: &[SocketAddr],
    current: &CancellationToken,
    read_timeout: Option<Duration>,
) -> Result<Connection> {
    let timeout = read_timeout.unwrap_or(Duration::from_secs(120));
    let pooled = {
        let mut idle = client.idle.lock().unwrap();
        idle.retain(|c| c.used.elapsed() < Duration::from_secs(30) && c.channel.available());
        idle.iter()
            .position(|c| {
                c.origin == url.origin() && c.proxy.as_ref() == proxy && addresses.contains(&c.peer)
            })
            .map(|i| idle.swap_remove(i))
    };
    if let Some(conn) = pooled {
        conn.channel.assign(current, timeout);
        return Ok(conn);
    }
    if let Some(proxy) = proxy {
        ensure!(
            matches!(proxy.scheme(), "http" | "https"),
            "expected HTTP or HTTPS proxy"
        );
    }
    let connect_timeout = Duration::from_secs(10);
    let tcp = wait(current, connect_timeout, TcpStream::connect(addresses))?;
    tcp.set_nodelay(true)?;
    let peer = tcp.peer_addr()?;
    let channel = Channel(Arc::new(Mutex::new(Socket {
        tcp,
        cancel: current.clone(),
        read_timeout: timeout.min(connect_timeout),
    })));
    let stream = if let Some(proxy) = proxy
        && proxy.scheme() == "https"
    {
        let outer = secure(client, proxy, channel.clone())?;
        let channel = ProxyChannel(Arc::new(Mutex::new(outer)));
        origin(client, url, Some(proxy), channel)?
    } else {
        origin(client, url, proxy, channel.clone())?
    };
    channel.assign(current, timeout);
    Ok(Connection {
        origin: url.origin(),
        proxy: proxy.cloned(),
        channel,
        peer,
        stream,
        used: Instant::now(),
    })
}

// Only the blocking Courierust worker touches the TCP stream. Cancelling the
// exchange must wake an outstanding read even on Windows, where shutting down
// a socket from another thread can leave the reader blocked until timeout.
fn wait<T>(
    cancel: &CancellationToken,
    limit: Duration,
    operation: impl Future<Output = io::Result<T>>,
) -> courierust::Result<T> {
    tokio::runtime::Handle::current().block_on(async {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(courierust::Error::io("upstream request cancelled")),
            result = tokio::time::timeout(limit, operation) => result
                .map_err(|_| courierust::Error::timeout("upstream I/O timed out"))?
                .map_err(Into::into),
        }
    })
}

struct Socket {
    tcp: TcpStream,
    cancel: CancellationToken,
    read_timeout: Duration,
}

#[derive(Clone)]
struct Channel(Arc<Mutex<Socket>>);

impl Channel {
    // A pooled connection must no longer observe the previous consumer's token.
    fn assign(&self, cancel: &CancellationToken, read_timeout: Duration) {
        let mut socket = self.0.lock().unwrap();
        socket.cancel = cancel.clone();
        socket.read_timeout = read_timeout;
    }
    fn available(&self) -> bool {
        // EOF and unsolicited bytes both disqualify an idle connection.
        self.0
            .lock()
            .unwrap()
            .tcp
            .try_read(&mut [0])
            .is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock)
    }
}

impl Read for Channel {
    fn read(&mut self, buf: &mut [u8]) -> courierust::Result<usize> {
        let mut socket = self.0.lock().unwrap();
        let Socket {
            tcp,
            cancel,
            read_timeout,
        } = &mut *socket;
        wait(cancel, *read_timeout, tcp.read(buf))
    }
}
impl Write for Channel {
    fn write(&mut self, buf: &[u8]) -> courierust::Result<usize> {
        let mut socket = self.0.lock().unwrap();
        let Socket { tcp, cancel, .. } = &mut *socket;
        wait(cancel, Duration::from_secs(120), tcp.write(buf))
    }
    fn flush(&mut self) -> courierust::Result<()> {
        Ok(())
    }
}

// A TLS tunnel needs its own reader and writer for the inner handshake.
// Both halves are used by the same blocking worker.
#[derive(Clone)]
struct ProxyChannel(Arc<Mutex<Box<dyn Transport>>>);
impl Read for ProxyChannel {
    fn read(&mut self, out: &mut [u8]) -> courierust::Result<usize> {
        self.0.lock().unwrap().read(out)
    }
}
impl Write for ProxyChannel {
    fn write(&mut self, data: &[u8]) -> courierust::Result<usize> {
        self.0.lock().unwrap().write(data)
    }
    fn flush(&mut self) -> courierust::Result<()> {
        self.0.lock().unwrap().flush()
    }
}

fn origin<T: Transport + Clone + 'static>(
    client: &ForwardClient,
    url: &Url,
    proxy: Option<&Url>,
    mut channel: T,
) -> Result<Box<dyn Transport>> {
    if url.scheme() != "https" {
        return Ok(Box::new(channel));
    }
    if let Some(proxy) = proxy {
        let authority = format!(
            "{}:{}",
            url.host_str().context("missing host")?,
            url.port_or_known_default().context("missing port")?
        );
        let mut headers = HeaderMap::new();
        headers.insert("host".into(), authority.clone().into());
        authenticate(proxy, &mut headers)?;
        let mut out = format!("CONNECT {authority} HTTP/1.1\r\n").into_bytes();
        h1::write_headers(&mut out, &headers)?;
        channel.write_all(&out)?;
        channel.flush()?;
        let mut input = BufReader::new(channel.clone(), 8192);
        let (status, _) = h1::parse_status_line(&input.read_until(b'\n', 8192)?)?;
        h1::read_headers(&mut input)?;
        ensure!(
            status.is_success() && input.buffered() == 0,
            "proxy CONNECT failed ({status})"
        );
    }
    secure(client, url, channel)
}
fn secure<T: Transport + Clone + 'static>(
    _client: &ForwardClient,
    url: &Url,
    channel: T,
) -> Result<Box<dyn Transport>> {
    #[cfg(test)]
    let roots = if let Some(der) = &_client.certificate {
        let mut roots = courierust::courierust_tls::RootStore::new();
        roots.add_der(der.clone());
        roots
    } else {
        super::super::system_tls()?.roots
    };
    #[cfg(not(test))]
    let roots = super::super::system_tls()?.roots;
    let connector = TlsConnector::new(ClientConfig {
        roots,
        now: crate::timestamps::now_seconds(),
        alpn: vec![b"http/1.1".to_vec()],
        ..Default::default()
    });
    let host = url
        .host_str()
        .context("missing host")?
        .trim_matches(['[', ']']);
    Ok(Box::new(
        connector
            .connect(host, channel.clone(), channel)
            .map_err(anyhow::Error::msg)?,
    ))
}

fn all_public(addrs: &[SocketAddr]) -> bool {
    !addrs.is_empty() && addrs.iter().all(|a| public_ip(a.ip()))
}

pub(super) fn public_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => !matches!(
            v4.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
                | [168, 63, 129, 16]
        ),
        // Global unicast only. Exclude transition ranges, special-purpose
        // assignments and documentation networks, including 3fff::/20.
        IpAddr::V6(v6) => {
            matches!(v6.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    v6.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..]
                )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_checks_domain_boundaries_ports_and_network_prefixes() -> Result<()> {
        let rules = [
            ".example.org:8443".into(),
            "[::1]:80".into(),
            "192.168.0.0/16".into(),
        ];
        for address in [
            "https://docs.example.org:8443/",
            "http://[::1]/",
            "http://192.168.1.20/",
        ] {
            assert!(bypassed(&rules, &Url::parse(address)?));
        }
        for address in [
            "https://docs.example.org/",
            "https://badexample.org:8443/",
            "http://[::1]:9000/",
            "https://192.169.1.20/",
        ] {
            assert!(!bypassed(&rules, &Url::parse(address)?));
        }
        Ok(())
    }

    #[tokio::test]
    async fn secure_proxy_tunnel_keeps_proxy_credentials_out_of_origin_request() -> Result<()> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as AsyncReader};
        use tokio_rustls::{TlsAcceptor, rustls};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let key = rcgen::KeyPair::generate()?;
        let cert = rcgen::CertificateParams::new(vec![
            "proxy.example.org".to_owned(),
            "origin.example.org".to_owned(),
        ])?
        .self_signed(&key)?;
        let tls = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            rustls_pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )?;
        let acceptor = TlsAcceptor::from(Arc::new(tls));
        let server = tokio::spawn(async move {
            let (tcp, _) = listener.accept().await?;
            let mut proxy = AsyncReader::new(acceptor.accept(tcp).await?);
            let mut line = String::new();
            while !line.ends_with("\r\n\r\n") {
                ensure!(proxy.read_line(&mut line).await? > 0)
            }
            assert!(line.starts_with("CONNECT origin.example.org:443 HTTP/1.1\r\n"));
            assert!(
                line.to_ascii_lowercase()
                    .contains("proxy-authorization: basic ")
            );
            proxy
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await?;
            proxy.flush().await?;
            let mut origin = AsyncReader::new(acceptor.accept(proxy.into_inner()).await?);
            line.clear();
            while !line.ends_with("\r\n\r\n") {
                ensure!(origin.read_line(&mut line).await? > 0)
            }
            assert!(line.starts_with("GET /events HTTP/1.1\r\n"));
            assert!(!line.to_ascii_lowercase().contains("proxy-authorization"));
            origin
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                .await?;
            origin.flush().await?;
            Ok::<_, anyhow::Error>(())
        });
        let client = ForwardClient::with_resolver(None, Some(cert.der()), move |_, _| addr);
        let request = tokio::task::spawn_blocking(move || -> Result<()> {
            let proxy = Url::parse("https://fixture:token@proxy.example.org/")?;
            let url = Url::parse("https://origin.example.org/events")?;
            let mut conn = open(
                &client,
                &url,
                Some(&proxy),
                &[addr],
                &CancellationToken::new(),
                Some(Duration::from_secs(5)),
            )?;
            let mut head = Vec::new();
            let mut headers = HeaderMap::new();
            headers.insert("host".into(), "origin.example.org".into());
            h1::write_request_head(
                &mut head,
                &Method::GET,
                &"/events".parse()?,
                Version::HTTP_11,
                &headers,
            )?;
            conn.stream.write_all(&head)?;
            conn.stream.flush()?;
            let (_, mut body) = crabforge_io::stream::receive(&mut *conn.stream, &Method::GET)?;
            assert_eq!(body.fill_buf()?, b"ok");
            Ok(())
        });
        request.await??;
        server.await??;
        Ok(())
    }

    #[tokio::test]
    async fn public_resolver_only_connects_to_public_unicast() -> anyhow::Result<()> {
        let public = "1.1.1.1:443".parse()?;
        let local = "[::1]:443".parse()?;
        assert!(!all_public(&[]));
        assert!(!all_public(&[public, local]));
        assert!(!all_public(&[local, public]));
        assert!(all_public(&[public, "[2606:4700:4700::1111]:443".parse()?]));
        for address in [
            "0.0.0.0",
            "10.0.0.1",
            "100.100.100.200",
            "169.254.169.254",
            "172.31.255.255",
            "192.168.2.3",
            "198.18.0.1",
            "224.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
            "2002:7f00:1::1",
            "fd00::1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(!public_ip(address.parse()?), "{address}");
        }
        let public = ForwardClient::public_web();
        for host in ["127.0.0.1", "[::1]", "[::ffff:10.1.2.3]"] {
            assert!(
                resolve(&public, &format!("http://{host}/").parse()?)
                    .await
                    .is_err()
            );
        }
        for host in ["1.1.1.1", "[2606:4700:4700::1111]"] {
            assert_eq!(
                resolve(&public, &format!("https://{host}/").parse()?).await?,
                [format!("{host}:443").parse::<SocketAddr>()?]
            );
        }
        Ok(())
    }
    #[tokio::test]
    async fn resolver_keeps_default_ports_and_address_family() -> Result<()> {
        for (uri, address) in [
            ("http://127.0.0.1/", "127.0.0.1:80"),
            ("https://[::1]/", "[::1]:443"),
            ("http://[::1]:8080/", "[::1]:8080"),
        ] {
            assert_eq!(
                resolve(&ForwardClient::new(), &uri.parse()?).await?,
                [address.parse::<SocketAddr>()?]
            );
        }
        Ok(())
    }
}
