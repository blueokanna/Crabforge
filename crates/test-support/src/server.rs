use crate::read;
pub use bytes::Bytes;
pub use courierust::courierust_http::{HeaderMap, StatusCode};
use courierust::{
    courierust_h1 as h1,
    courierust_http::{Method, PathAndQuery, Version},
};
pub use crabforge_io::{Body, IntoResponse, Json, Response};
use futures_util::{TryStreamExt, future::BoxFuture};
use std::{io, sync::Arc};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpListener,
    task::JoinSet,
};

pub struct Incoming {
    pub uri: PathAndQuery,
    pub headers: HeaderMap,
    pub body: Bytes,
    pub param: String,
}

pub struct Route {
    method: Option<Method>,
    handler: Box<dyn Fn(Incoming) -> BoxFuture<'static, Response> + Send + Sync>,
}

pub fn any<F, Fut, R>(handler: F) -> Route
where
    F: Fn(Incoming) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = R> + Send + 'static,
    R: IntoResponse,
{
    Route {
        method: None,
        handler: Box::new(move |request| {
            let result = handler(request);
            Box::pin(async move { result.await.into_response() })
        }),
    }
}

pub fn post<F, Fut, R>(handler: F) -> Route
where
    F: Fn(Incoming) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = R> + Send + 'static,
    R: IntoResponse,
{
    Route {
        method: Some(Method::POST),
        ..any(handler)
    }
}

pub fn get<F, Fut, R>(handler: F) -> Route
where
    F: Fn(Incoming) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = R> + Send + 'static,
    R: IntoResponse,
{
    Route {
        method: Some(Method::GET),
        ..any(handler)
    }
}

#[derive(Default)]
pub struct Router {
    routes: Vec<(&'static str, Route)>,
    fallback: Option<Route>,
    observer: Option<tokio::sync::mpsc::UnboundedSender<String>>,
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn route(mut self, path: &'static str, route: Route) -> Self {
        self.routes.push((path, route));
        self
    }
    pub fn fallback(mut self, route: Route) -> Self {
        self.fallback = Some(route);
        self
    }
    pub fn merge(mut self, other: Self) -> Self {
        self.routes.extend(other.routes);
        self
    }
    pub fn observe(mut self, sender: tokio::sync::mpsc::UnboundedSender<String>) -> Self {
        self.observer = Some(sender);
        self
    }
    async fn handle(
        &self,
        paths: &matchit::Router<usize>,
        method: Method,
        mut request: Incoming,
    ) -> Response {
        if let Some(sender) = &self.observer {
            let _ = sender.send(request.uri.path().into());
        }
        let route = match paths.at(request.uri.path()) {
            Ok(found) => {
                request.param = found
                    .params
                    .iter()
                    .next()
                    .map(|(_, v)| v.to_owned())
                    .unwrap_or_default();
                &self.routes[*found.value].1
            }
            Err(_) => match &self.fallback {
                Some(route) => route,
                None => return StatusCode::NOT_FOUND.into_response(),
            },
        };
        if route.method.as_ref().is_some_and(|m| m != &method) {
            return StatusCode::METHOD_NOT_ALLOWED.into_response();
        }
        (route.handler)(request).await
    }
}

pub async fn serve(listener: TcpListener, app: Router) -> io::Result<()> {
    let app = Arc::new(app);
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {let (tcp, _) = accepted?; connections.spawn(serve_io(tcp, app.clone()));}
            Some(result) = connections.join_next(), if !connections.is_empty() => { result.unwrap(); }
        }
    }
}

pub async fn serve_io(
    io: impl AsyncRead + AsyncWrite + Send + Sync + Unpin + 'static,
    app: Arc<Router>,
) {
    let mut paths = matchit::Router::new();
    for (index, (path, _)) in app.routes.iter().enumerate() {
        paths.insert(*path, index).unwrap();
    }
    let mut socket = BufReader::new(io);
    while let Ok(true) = exchange(&mut socket, &app, &paths).await {}
}

async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut BufReader<S>,
    app: &Router,
    paths: &matchit::Router<usize>,
) -> anyhow::Result<bool> {
    let line = h1::parse_request_line(&read::line(socket).await?)?;
    let headers = read::headers(socket).await?;
    let keep = h1::keep_alive_requested(line.version, &headers);
    let framing = h1::body_length(&headers, Some(&line.method), None)?;
    if headers.contains_key("expect") {
        socket.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await?;
        socket.flush().await?;
    }
    let body = if framing == h1::BodyLen::None {
        Bytes::new()
    } else {
        read::chunks(&mut *socket, framing)
            .try_fold(bytes::BytesMut::new(), |mut data, part| async move {
                anyhow::ensure!(
                    data.len() + part.len() <= 256 * 1024 * 1024,
                    "fixture request too large"
                );
                data.extend_from_slice(&part);
                Ok(data)
            })
            .await?
            .freeze()
    };
    let head = line.method == Method::HEAD;
    let mut reply = app
        .handle(
            paths,
            line.method,
            Incoming {
                uri: line.target,
                headers,
                body,
                param: String::new(),
            },
        )
        .await
        .into_wire();
    let keep = keep && !h1::wants_close(&reply.headers);
    if !keep {
        reply.headers.insert("connection".into(), "close".into());
    }
    let bodyless = reply.status.is_informational() || matches!(reply.status.as_u16(), 204 | 304);
    let chunked =
        !bodyless && reply.body.len().is_none() && !reply.headers.contains_key("content-length");
    if chunked {
        reply
            .headers
            .insert("transfer-encoding".into(), "chunked".into());
    } else if !bodyless
        && !reply.headers.contains_key("content-length")
        && let Some(n) = reply.body.len()
    {
        reply
            .headers
            .insert("content-length".into(), n.to_string().into());
    }
    let mut buf = Vec::new();
    h1::write_response_head(&mut buf, reply.status, Version::HTTP_11, &reply.headers)?;
    socket.write_all(&buf).await?;
    socket.flush().await?;
    if !head && !bodyless {
        while let Some(data) = reply.body.try_next().await? {
            if data.is_empty() {
                continue;
            }
            if chunked {
                buf.clear();
                h1::encode_chunk(&data, &mut buf);
                socket.write_all(&buf).await?;
            } else {
                socket.write_all(&data).await?;
            }
            socket.flush().await?;
        }
        if chunked {
            socket.write_all(h1::CHUNKED_END).await?;
            socket.flush().await?;
        }
    }
    if !keep {
        socket.shutdown().await?;
    }
    Ok(keep)
}
