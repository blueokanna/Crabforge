use crate::{
    service::Connection,
    subscription_plugins::{CacheActivity, ServedBy},
    translate::Format,
    usage::tokens::AdapterUsage,
};
use anyhow::{Result, ensure};
use bytes::Bytes;
use courierust::courierust_http::{
    HeaderName, HeaderValue, Method, PathAndQuery, Request, request::RequestHead,
};
use std::{ops::Deref, sync::Arc};
use url::{Position, Url};

pub(crate) use crabforge_io::Body;
pub(crate) type Response = crabforge_io::Response<Routing>;

pub(crate) fn reply(content_type: &str, body: Body) -> Response {
    ([("content-type", content_type)], body).into_response()
}

#[derive(Default)]
pub(crate) struct Routing {
    pub usage: Option<AdapterUsage>,
    pub cache: Option<Arc<CacheActivity>>,
    pub served: Option<ServedBy>,
    pub images: Option<nextjson::Value>,
    pub format: Option<Format>,
    pub upstream_limit: bool,
}

pub(crate) trait IntoResponse {
    fn into_response(self) -> Response;
}
impl<T: crabforge_io::IntoResponse> IntoResponse for T {
    fn into_response(self) -> Response {
        Response::from_wire(crabforge_io::IntoResponse::into_response(self).into_wire())
    }
}

#[derive(Clone)]
pub(crate) struct Parts {
    pub head: RequestHead,
    pub source: Option<Connection>,
    pub authority: Option<String>,
}
impl Deref for Parts {
    type Target = RequestHead;
    fn deref(&self) -> &Self::Target {
        &self.head
    }
}

impl Parts {
    pub fn new(method: Method, uri: PathAndQuery) -> Self {
        Self {
            head: RequestHead::new(method, uri),
            source: None,
            authority: None,
        }
    }
    pub fn internal(method: Method, path: &str, source: Connection) -> Result<Self> {
        let mut parts = Self::new(method, path.parse()?);
        parts.source = Some(source);
        Ok(parts)
    }
    pub fn header(mut self, name: &'static str, value: impl AsRef<str>) -> Result<Self> {
        self.head.headers.append(
            name.into(),
            HeaderValue::from_bytes(value.as_ref().as_bytes())?,
        );
        Ok(self)
    }
}

/// A submission owns its absolute destination separately from the origin-form
/// target sent over a direct connection. Never log the URL or credential headers.
#[derive(Clone)]
pub(crate) struct Outbound {
    pub url: Url,
    pub request: Request<Vec<Bytes>>,
}

impl std::fmt::Debug for Outbound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outbound")
            .field("method", &self.request.method)
            .finish_non_exhaustive()
    }
}

pub(crate) struct Submission(Result<Outbound>);

impl Submission {
    pub fn new(method: Method, target: impl AsRef<str>) -> Self {
        Self((|| {
            let url = Url::parse(target.as_ref())?;
            ensure!(
                matches!(url.scheme(), "http" | "https")
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.fragment().is_none(),
                "invalid upstream destination"
            );
            let path = PathAndQuery::from_bytes(url[Position::BeforePath..].as_bytes())?;
            Ok(Outbound {
                url,
                request: Request::new(method, path),
            })
        })())
    }
    pub fn get(target: impl AsRef<str>) -> Self {
        Self::new(Method::GET, target)
    }
    pub fn post(target: impl AsRef<str>) -> Self {
        Self::new(Method::POST, target)
    }
    pub fn header(mut self, name: &str, value: impl Into<HeaderValue>) -> Self {
        self.0 = self.0.and_then(|mut submission| {
            let name = HeaderName::from_bytes(name.as_bytes())?;
            let value = value.into();
            ensure!(
                courierust::courierust_http::header::is_valid_field_value(value.as_bytes()),
                "invalid upstream header value"
            );
            submission.request.headers.append(name, value);
            Ok(submission)
        });
        self
    }
    pub fn destination(self, url: &Url) -> Self {
        Self(self.0.and_then(|original| {
            let mut next = Self::new(original.request.method, url).0?;
            next.request.headers = original.request.headers;
            Ok(next)
        }))
    }
    pub fn segments(self, body: Vec<Bytes>) -> Result<Outbound> {
        let mut outbound = self.0?;
        outbound.request.body = body;
        Ok(outbound)
    }
}
