//! Async gateway payloads carried by Courierust responses. Dropping a payload
//! drops its producer and releases any upstream leases held by the stream.
pub mod stream;
use anyhow::{Result, ensure};
use bytes::{Bytes, BytesMut};
use courierust::courierust_http::{HeaderName, HeaderValue, Response as Wire, StatusCode};
use futures_util::{Stream, StreamExt, TryStreamExt, stream::BoxStream};
use std::{
    ops::{Deref, DerefMut},
    pin::Pin,
    task::{Context, Poll},
};

/// Courierust's raw HTTP/1 trace includes authorization and proxy headers.
pub fn check_request_privacy() -> Result<()> {
    ensure!(
        std::env::var_os("COURIERUST_DUMP_REQUEST").is_none(),
        "unset COURIERUST_DUMP_REQUEST before sending authenticated requests"
    );
    Ok(())
}

pub struct Body {
    stream: BoxStream<'static, Result<Bytes>>,
    remaining: Option<usize>,
}

impl Body {
    pub fn empty() -> Self {
        Bytes::new().into()
    }

    pub fn from_stream<S, T, E>(stream: S) -> Self
    where
        S: Stream<Item = Result<T, E>> + Send + 'static,
        T: Into<Bytes> + 'static,
        E: Into<anyhow::Error> + 'static,
    {
        Self {
            stream: stream.map_ok(Into::into).map_err(Into::into).boxed(),
            remaining: None,
        }
    }

    pub fn len(&self) -> Option<usize> {
        self.remaining
    }

    pub fn is_empty(&self) -> bool {
        self.remaining == Some(0)
    }

    pub fn into_data_stream(self) -> BoxStream<'static, Result<Bytes>> {
        self.stream
    }

    pub fn limited(self, limit: usize) -> Self {
        if self.remaining.is_some_and(|len| len <= limit) {
            return self;
        }
        Self::from_stream(futures_util::stream::try_unfold(
            (self.stream, limit),
            |(mut stream, limit)| async move {
                let Some(data) = stream.try_next().await? else {
                    return Ok::<_, anyhow::Error>(None);
                };
                ensure!(data.len() <= limit, "response body exceeds limit");
                let left = limit - data.len();
                Ok(Some((data, (stream, left))))
            },
        ))
    }

    pub fn observe<S>(self, wrap: impl FnOnce(Self) -> S) -> Self
    where
        S: Stream<Item = Result<Bytes>> + Send + 'static,
    {
        let remaining = self.remaining;
        Self {
            stream: wrap(self).boxed(),
            remaining,
        }
    }

    pub async fn read(self, limit: usize) -> Result<Bytes> {
        let mut chunks = self.stream;
        let mut data = BytesMut::new();
        while let Some(chunk) = chunks.try_next().await? {
            ensure!(
                chunk.len() <= limit - data.len(),
                "response body exceeds limit"
            );
            data.extend_from_slice(&chunk);
        }
        Ok(data.freeze())
    }
}

impl Stream for Body {
    type Item = Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let item = self.stream.poll_next_unpin(cx);
        match &item {
            Poll::Ready(Some(Ok(bytes))) => {
                self.remaining = self.remaining.map(|n| n.saturating_sub(bytes.len()))
            }
            Poll::Ready(None) => self.remaining = Some(0),
            _ => {}
        }
        item
    }
}

impl<T: Into<Bytes>> From<T> for Body {
    fn from(value: T) -> Self {
        let data = value.into();
        let remaining = Some(data.len());
        let stream = futures_util::stream::iter((!data.is_empty()).then_some(Ok(data))).boxed();
        Self { stream, remaining }
    }
}

/// Routing metadata stays local even when the wire response is forwarded.
pub struct Response<M = ()> {
    wire: Wire<Body>,
    pub meta: Box<M>,
}

impl<M> std::fmt::Debug for Response<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("length", &self.body.len())
            .finish_non_exhaustive()
    }
}
impl<M> Deref for Response<M> {
    type Target = Wire<Body>;
    fn deref(&self) -> &Self::Target {
        &self.wire
    }
}
impl<M> DerefMut for Response<M> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.wire
    }
}
impl<M: Default> Response<M> {
    pub fn from_wire(wire: Wire<Body>) -> Self {
        Self {
            wire,
            meta: Box::default(),
        }
    }
}
impl<M> Response<M> {
    pub fn into_wire(self) -> Wire<Body> {
        self.wire
    }
    pub fn split(mut self) -> (Self, Body) {
        let body = std::mem::replace(&mut self.body, Body::empty());
        (self, body)
    }
    pub fn with_body(mut self, body: Body) -> Self {
        self.body = body;
        self
    }
    pub fn map_body(self, map: impl FnOnce(Body) -> Body) -> Self {
        let (reply, body) = self.split();
        reply.with_body(map(body))
    }
}

pub trait IntoResponse {
    fn into_response(self) -> Response;
}
impl IntoResponse for Response {
    fn into_response(self) -> Response {
        self
    }
}
impl IntoResponse for StatusCode {
    fn into_response(self) -> Response {
        Response::from_wire(Wire::new(self).with_body(Body::empty()))
    }
}
impl IntoResponse for Body {
    fn into_response(self) -> Response {
        Response::from_wire(Wire::ok().with_body(self))
    }
}
impl IntoResponse for String {
    fn into_response(self) -> Response {
        (
            [("content-type", "text/plain; charset=utf-8")],
            Body::from(self),
        )
            .into_response()
    }
}
impl IntoResponse for &'static str {
    fn into_response(self) -> Response {
        (
            [("content-type", "text/plain; charset=utf-8")],
            Body::from(self),
        )
            .into_response()
    }
}
impl IntoResponse for Bytes {
    fn into_response(self) -> Response {
        (
            [("content-type", "application/octet-stream")],
            Body::from(self),
        )
            .into_response()
    }
}
impl IntoResponse for Vec<u8> {
    fn into_response(self) -> Response {
        Bytes::from(self).into_response()
    }
}
pub struct Json(pub nextjson::Value);
impl IntoResponse for Json {
    fn into_response(self) -> Response {
        (
            [("content-type", "application/json")],
            Body::from(self.0.to_string()),
        )
            .into_response()
    }
}
impl<R: IntoResponse> IntoResponse for (StatusCode, R) {
    fn into_response(self) -> Response {
        let mut reply = self.1.into_response();
        reply.status = self.0;
        reply
    }
}
impl<V: AsRef<str>, R: IntoResponse, const N: usize> IntoResponse for ([(&str, V); N], R) {
    fn into_response(self) -> Response {
        let mut reply = self.1.into_response();
        for (name, value) in self.0 {
            let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_bytes(value.as_ref().as_bytes()),
            ) else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            reply.headers.insert(name, value);
        }
        reply
    }
}
impl<A, B, R> IntoResponse for (A, B, R)
where
    (A, Response): IntoResponse,
    (B, R): IntoResponse,
{
    fn into_response(self) -> Response {
        (self.0, (self.1, self.2).into_response()).into_response()
    }
}
impl<A, B, C, R> IntoResponse for (A, B, C, R)
where
    (A, Response): IntoResponse,
    (B, C, R): IntoResponse,
{
    fn into_response(self) -> Response {
        (self.0, (self.1, self.2, self.3).into_response()).into_response()
    }
}

impl IntoResponse for &'static [u8] {
    fn into_response(self) -> Response {
        Bytes::from_static(self).into_response()
    }
}
impl<R: IntoResponse, E: IntoResponse> IntoResponse for Result<R, E> {
    fn into_response(self) -> Response {
        match self {
            Ok(reply) => reply.into_response(),
            Err(err) => err.into_response(),
        }
    }
}
impl<V: AsRef<str>, const N: usize> IntoResponse for [(&str, V); N] {
    fn into_response(self) -> Response {
        (self, Body::empty()).into_response()
    }
}
impl<R: IntoResponse> IntoResponse for (courierust::courierust_http::HeaderMap, R) {
    fn into_response(self) -> Response {
        let mut reply = self.1.into_response();
        for (name, value) in self.0.into_vec() {
            reply.headers.insert(name, value);
        }
        reply
    }
}
