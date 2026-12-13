use anyhow::{Result, ensure};
use bytes::{Bytes, BytesMut};
use courierust::{
    courierust_h1::{self as h1, BodyLen},
    courierust_http::{
        HeaderMap, HeaderName, HeaderValue, Method, Response as WireResponse, StatusCode, Version,
        uri::Url,
    },
};
use crabforge_io::Body;
use futures_util::TryStreamExt;
use std::{
    fmt::Display,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};

mod read;
pub mod server;

/// Async-facing loopback client for exercising a gateway or installed reference binary.
#[derive(Clone, Copy)]
pub struct Client {
    timeout: Duration,
}

impl Default for Client {
    fn default() -> Self {
        Self::with_timeout(Duration::from_secs(30))
    }
}

impl Client {
    pub fn with_timeout(timeout: Duration) -> Self {
        Self { timeout }
    }

    pub fn get(self, url: impl AsRef<str>) -> TestRequest {
        self.request(Method::GET, url.as_ref())
    }

    pub fn post(self, url: impl AsRef<str>) -> TestRequest {
        self.request(Method::POST, url.as_ref())
    }

    pub fn delete(self, url: impl AsRef<str>) -> TestRequest {
        self.request(Method::DELETE, url.as_ref())
    }

    fn request(self, method: Method, url: &str) -> TestRequest {
        TestRequest {
            method,
            url: Url::parse(url),
            headers: Ok(HeaderMap::new()),
            body: Vec::new(),
            timeout: self.timeout,
        }
    }
}

pub struct TestRequest {
    method: Method,
    url: courierust::Result<Url>,
    headers: courierust::Result<HeaderMap>,
    body: Vec<u8>,
    timeout: Duration,
}

impl TestRequest {
    pub fn header(mut self, name: &str, value: impl AsRef<str>) -> Self {
        self.headers = self.headers.and_then(|mut headers| {
            headers.append(
                HeaderName::from_bytes(name.as_bytes())?,
                HeaderValue::from_bytes(value.as_ref().as_bytes())?,
            );
            Ok(headers)
        });
        self
    }

    pub fn bearer_auth(self, token: impl Display) -> Self {
        self.header("authorization", format!("Bearer {token}"))
    }

    pub fn body(self, value: impl Into<String>) -> Self {
        self.body_bytes(value.into().into_bytes())
    }

    pub fn body_bytes(mut self, value: Vec<u8>) -> Self {
        self.body = value;
        self
    }

    pub async fn send(self) -> Result<Response> {
        // The gateway's simulated clock can advance between two real network reads.
        let deadline = Instant::now() + self.timeout;
        timeout(self.timeout, self.exchange(deadline)).await?
    }

    async fn exchange(self, deadline: Instant) -> Result<Response> {
        let url = self.url?;
        ensure!(
            url.scheme == "http" && url.userinfo.is_none(),
            "expected a plain HTTP URL"
        );
        let mut headers = self.headers?;
        if !headers.contains_key("host") {
            headers.insert(
                "host".into(),
                HeaderValue::from_bytes(url.authority().as_bytes())?,
            );
        }
        if !headers.contains_key("content-length")
            && !headers.contains_key("transfer-encoding")
            && (self.method == Method::POST || !self.body.is_empty())
        {
            headers.insert(
                "content-length".into(),
                HeaderValue::from_bytes(h1::IToA::new(self.body.len()).as_slice())?,
            );
        }
        headers.insert("connection".into(), HeaderValue::from_static("close"));
        let framing = h1::body_length(&headers, Some(&self.method), None)?;
        let mut head = Vec::new();
        h1::write_request_head(
            &mut head,
            &self.method,
            &url.path_and_query,
            Version::HTTP_11,
            &headers,
        )?;
        let mut socket = TcpStream::connect((url.host.as_str(), url.port)).await?;
        socket.write_all(&head).await?;
        if framing == BodyLen::Chunked {
            head.clear();
            if !self.body.is_empty() {
                h1::encode_chunk(&self.body, &mut head);
            }
            head.extend_from_slice(h1::CHUNKED_END);
            socket.write_all(&head).await?;
        } else {
            socket.write_all(&self.body).await?;
        }
        let mut reader = BufReader::with_capacity(16 * 1024, socket);
        loop {
            let (status, version) = h1::parse_status_line(&read::line(&mut reader).await?)?;
            let headers = read::headers(&mut reader).await?;
            if status.is_informational() && status != StatusCode::SWITCHING_PROTOCOLS {
                continue;
            }
            let framing = h1::body_length(&headers, Some(&self.method), Some(status))?;
            let body = if status.is_informational()
                || status == StatusCode::NO_CONTENT
                || status == StatusCode::NOT_MODIFIED
            {
                Body::empty()
            } else {
                Body::from_stream(read::chunks(reader, framing))
            };
            let mut reply = WireResponse::new(status).with_body(body);
            reply.version = version;
            reply.headers = headers;
            return Ok(Response { reply, deadline });
        }
    }
}

pub struct Response {
    reply: WireResponse<Body>,
    deadline: Instant,
}

impl Response {
    pub fn status(&self) -> StatusCode {
        self.reply.status
    }
    pub fn headers(&self) -> &HeaderMap {
        &self.reply.headers
    }

    pub fn error_for_status(self) -> Result<Self> {
        ensure!(
            !self.status().is_client_error() && !self.status().is_server_error(),
            "HTTP {}",
            self.status()
        );
        Ok(self)
    }

    pub async fn chunk(&mut self) -> Result<Option<Bytes>> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        match timeout(remaining, self.reply.body.try_next()).await {
            Ok(chunk) => chunk,
            Err(err) => {
                self.reply.body = Body::empty();
                Err(err.into())
            }
        }
    }

    pub async fn bytes(mut self) -> Result<Bytes> {
        let mut data = BytesMut::new();
        while let Some(chunk) = self.chunk().await? {
            data.extend_from_slice(&chunk);
        }
        Ok(data.freeze())
    }

    pub async fn text(self) -> Result<String> {
        Ok(String::from_utf8(self.bytes().await?.to_vec())?)
    }
}
