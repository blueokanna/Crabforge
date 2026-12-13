use anyhow::{Context, Result, anyhow, ensure};
use bytes::{Buf, Bytes, BytesMut};
use courierust::{courierust_h1::parse_version, courierust_http::Version as WireVersion};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, Uri, Version, header};
use std::net::Ipv6Addr;
use tokio::{
    io::{AsyncWrite, AsyncWriteExt},
    sync::mpsc,
};

const HEAD_LIMIT: usize = 32 * 1024;
const FIELD_LIMIT: usize = 100;
const CHUNK_LINE_LIMIT: usize = 1024;
const TRAILER_LIMIT: usize = 8 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Framing {
    Length(u64),
    Chunked,
}

impl Framing {
    pub(super) fn is_empty(self) -> bool {
        matches!(self, Self::Length(0))
    }
}

pub(super) struct Head {
    pub(super) request: Request<()>,
    pub(super) framing: Framing,
    pub(super) keep_alive: bool,
    pub(super) expect_continue: bool,
}

pub(super) struct Input {
    chunks: mpsc::Receiver<Bytes>,
    buffer: BytesMut,
}

enum LineError {
    TooLong,
    Invalid,
}

impl LineError {
    fn status(self, too_long: StatusCode) -> StatusCode {
        match self {
            Self::TooLong => too_long,
            Self::Invalid => StatusCode::BAD_REQUEST,
        }
    }
}

impl Input {
    pub(super) fn new(chunks: mpsc::Receiver<Bytes>) -> Self {
        Self {
            chunks,
            buffer: BytesMut::new(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    // Only used after the final response and write shutdown. Do not parse
    // chunks, allocate a request body or admit a pipelined request here.
    pub(super) async fn discard_upload(&mut self, framing: Framing) {
        const LIMIT: u64 = 64 * 1024;
        let length = match framing {
            Framing::Length(length) => length.min(LIMIT),
            Framing::Chunked => LIMIT,
        };
        let mut remaining = (length as usize).saturating_sub(self.buffer.len());
        while remaining > 0
            && let Some(chunk) = self.chunks.recv().await
        {
            remaining = remaining.saturating_sub(chunk.len());
        }
    }

    async fn more(&mut self) -> Result<()> {
        let chunk = self.chunks.recv().await.context("client disconnected")?;
        self.buffer.extend_from_slice(&chunk);
        Ok(())
    }

    // Read only within this section's budget, even if the buffer already holds the next request.
    async fn line_end(&mut self, start: usize, limit: usize) -> Result<usize, LineError> {
        let mut scanned = start;
        loop {
            let end = self.buffer.len().min(limit);
            if let Some(offset) = self.buffer[scanned..end].iter().position(|&b| b == b'\n') {
                let end = scanned + offset + 1;
                if self.buffer[start..end]
                    .strip_suffix(b"\r\n")
                    .is_some_and(|line| !line.contains(&b'\r'))
                {
                    return Ok(end);
                }
                return Err(LineError::Invalid);
            }
            if end == limit {
                return Err(LineError::TooLong);
            }
            scanned = end;
            self.more().await.map_err(|_| LineError::Invalid)?;
        }
    }

    pub(super) async fn head(&mut self) -> Result<Head, StatusCode> {
        let mut start = 0;
        let (mut request, mut start) = loop {
            let end = self.line_end(start, HEAD_LIMIT).await.map_err(|error| {
                error.status(if start == 0 {
                    StatusCode::URI_TOO_LONG
                } else {
                    StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE
                })
            })?;
            if end != start + 2 {
                break (request_line(&self.buffer[start..end - 2])?, end);
            }
            start = end;
        };
        loop {
            let end = self
                .line_end(start, HEAD_LIMIT)
                .await
                .map_err(|error| error.status(StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE))?;
            if end == start + 2 {
                let head = request_head(request)?;
                self.buffer.advance(end);
                return Ok(head);
            }
            let headers = request.headers_mut();
            if headers.len() == FIELD_LIMIT {
                return Err(StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE);
            }
            let (name, value) =
                field(&self.buffer[start..end - 2]).ok_or(StatusCode::BAD_REQUEST)?;
            headers.append(name, value);
            start = end;
        }
    }

    pub(super) async fn body(
        &mut self,
        framing: Framing,
        expect_continue: bool,
        limit: usize,
        write: &mut (impl AsyncWrite + Unpin),
    ) -> Result<Bytes> {
        // The gateway calls this only after checking credentials and taking a body slot.
        ensure!(
            !matches!(framing, Framing::Length(n) if n > limit as u64),
            "request body too large"
        );
        if expect_continue && !framing.is_empty() && self.is_empty() {
            write.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await?;
            write.flush().await?;
        }
        let mut body = BytesMut::new();
        match framing {
            Framing::Length(length) => self.append_data(&mut body, length as usize).await?,
            Framing::Chunked => loop {
                let end = self
                    .line_end(0, CHUNK_LINE_LIMIT)
                    .await
                    .map_err(|_| anyhow!("invalid chunk size line"))?;
                let length = chunk_size(&self.buffer[..end - 2])
                    .context("invalid chunk size or extension")?;
                self.buffer.advance(end);
                if length == 0 {
                    self.trailers().await?;
                    break;
                }
                ensure!(length <= limit - body.len(), "request body too large");
                self.append_data(&mut body, length).await?;
                while !self.buffer.starts_with(b"\r\n") {
                    ensure!(
                        b"\r\n".starts_with(&self.buffer),
                        "missing chunk terminator"
                    );
                    self.more().await?;
                }
                self.buffer.advance(2);
            },
        }
        Ok(body.freeze())
    }

    async fn append_data(&mut self, body: &mut BytesMut, mut length: usize) -> Result<()> {
        while length != 0 {
            if self.is_empty() {
                self.more().await?;
            }
            let take = self.buffer.len().min(length);
            body.extend_from_slice(&self.buffer[..take]);
            self.buffer.advance(take);
            length -= take;
        }
        Ok(())
    }

    async fn trailers(&mut self) -> Result<()> {
        let mut start = 0;
        let mut count = 0;
        loop {
            let end = self
                .line_end(start, TRAILER_LIMIT)
                .await
                .map_err(|_| anyhow!("invalid trailer line"))?;
            if end == start + 2 {
                self.buffer.advance(end);
                return Ok(());
            }
            ensure!(count < FIELD_LIMIT, "too many trailers");
            let (name, _) = field(&self.buffer[start..end - 2]).context("invalid trailer field")?;
            ensure!(
                name != header::CONTENT_LENGTH
                    && name != header::TRANSFER_ENCODING
                    && name != header::HOST,
                "forbidden trailer field"
            );
            start = end;
            count += 1;
        }
    }
}

fn request_line(line: &[u8]) -> Result<Request<()>, StatusCode> {
    let mut parts = line.split(|&byte| byte == b' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let method = Method::from_bytes(method).map_err(|_| StatusCode::BAD_REQUEST)?;
    let uri = request_target(&method, target).ok_or(StatusCode::BAD_REQUEST)?;
    let version = match parse_version(version) {
        Ok(WireVersion::HTTP_11) => Version::HTTP_11,
        Ok(WireVersion::HTTP_10) => Version::HTTP_10,
        _ if matches!(
            version,
            [b'H', b'T', b'T', b'P', b'/', b'0'..=b'9', b'.', b'0'..=b'9']
        ) =>
        {
            return Err(StatusCode::HTTP_VERSION_NOT_SUPPORTED);
        }
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    Request::builder()
        .method(method)
        .uri(uri)
        .version(version)
        .body(())
        .map_err(|_| StatusCode::BAD_REQUEST)
}

fn request_target(method: &Method, target: &[u8]) -> Option<Uri> {
    if !target
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/?[]%".contains(byte))
        || !valid_percent_encoding(target)
    {
        return None;
    }
    let uri = Uri::try_from(target).ok()?;
    let valid = if method == Method::CONNECT {
        uri.scheme().is_none()
            && uri.path_and_query().is_none()
            && valid_authority(std::str::from_utf8(target).ok()?, true)
    } else if target == b"*" {
        method == Method::OPTIONS
    } else {
        (target.starts_with(b"/")
            || uri.scheme().is_some_and(|_| {
                uri.authority()
                    .is_some_and(|authority| valid_authority(authority.as_str(), false))
            }))
            && !uri
                .path_and_query()
                .is_some_and(|path| path.as_str().contains(['[', ']']))
    };
    valid.then_some(uri)
}

fn valid_percent_encoding(value: &[u8]) -> bool {
    value.iter().enumerate().all(|(index, &byte)| {
        byte != b'%'
            || value
                .get(index + 1..index + 3)
                .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
    })
}

fn valid_authority(authority: &str, require_port: bool) -> bool {
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
        _ => (authority, None),
    };
    let valid_host = if let Some(literal) = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
    {
        literal.parse::<Ipv6Addr>().is_ok()
    } else {
        !host.is_empty()
            && host
                .as_bytes()
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=%".contains(byte))
            && valid_percent_encoding(host.as_bytes())
    };
    valid_host
        && match port {
            Some(port) => {
                (!require_port || !port.is_empty())
                    && port.bytes().all(|byte| byte.is_ascii_digit())
            }
            None => !require_port,
        }
}

fn field(line: &[u8]) -> Option<(HeaderName, HeaderValue)> {
    let colon = line.iter().position(|&byte| byte == b':')?;
    let name = HeaderName::from_bytes(&line[..colon]).ok()?;
    let value = after_ows(&line[colon + 1..]);
    let end = value
        .iter()
        .rposition(|&byte| !matches!(byte, b' ' | b'\t'))
        .map_or(0, |index| index + 1);
    Some((name, HeaderValue::from_bytes(&value[..end]).ok()?))
}

fn request_head(request: Request<()>) -> Result<Head, StatusCode> {
    let headers = request.headers();
    let http11 = request.version() == Version::HTTP_11;
    let mut hosts = headers.get_all(header::HOST).iter();
    let valid_host = match hosts.next() {
        Some(host) => host
            .to_str()
            .is_ok_and(|host| host.is_empty() || valid_authority(host, false)),
        None => !http11,
    };
    if !valid_host
        || hosts.next().is_some()
        || headers.get_all(header::UPGRADE).iter().nth(1).is_some()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let framing = request_framing(headers, http11)?;
    let mut expect_continue = false;
    if http11 {
        for value in headers.get_all(header::EXPECT) {
            if !value.as_bytes().eq_ignore_ascii_case(b"100-continue") {
                return Err(StatusCode::EXPECTATION_FAILED);
            }
            expect_continue = true;
        }
    }
    let has_connection_token = |token: &[u8]| {
        headers
            .get_all(header::CONNECTION)
            .iter()
            .flat_map(|value| value.as_bytes().split(|&byte| byte == b','))
            .any(|part| part.trim_ascii().eq_ignore_ascii_case(token))
    };
    let keep_alive =
        !has_connection_token(b"close") && (http11 || has_connection_token(b"keep-alive"));
    Ok(Head {
        request,
        framing,
        keep_alive,
        expect_continue,
    })
}

fn request_framing(headers: &HeaderMap, http11: bool) -> Result<Framing, StatusCode> {
    if headers.contains_key(header::TRANSFER_ENCODING) {
        if !http11 || headers.contains_key(header::CONTENT_LENGTH) {
            return Err(StatusCode::BAD_REQUEST);
        }
        let mut count = 0;
        let mut chunked = false;
        for coding in headers
            .get_all(header::TRANSFER_ENCODING)
            .iter()
            .flat_map(|value| value.as_bytes().split(|&byte| byte == b','))
            .map(<[u8]>::trim_ascii)
        {
            if chunked || coding.is_empty() || !coding.iter().all(is_token_byte) {
                return Err(StatusCode::BAD_REQUEST);
            }
            chunked = coding.eq_ignore_ascii_case(b"chunked");
            count += 1;
        }
        return match (chunked, count) {
            (true, 1) => Ok(Framing::Chunked),
            (true, _) => Err(StatusCode::NOT_IMPLEMENTED),
            _ => Err(StatusCode::BAD_REQUEST),
        };
    }
    let mut lengths = headers.get_all(header::CONTENT_LENGTH).iter();
    let Some(length) = lengths.next() else {
        return Ok(Framing::Length(0));
    };
    if lengths.next().is_some() || !length.as_bytes().iter().all(u8::is_ascii_digit) {
        return Err(StatusCode::BAD_REQUEST);
    }
    length
        .to_str()
        .ok()
        .and_then(|value| value.parse().ok())
        .map(Framing::Length)
        .ok_or(StatusCode::BAD_REQUEST)
}

fn is_token_byte(byte: &u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(byte)
}

fn after_ows(value: &[u8]) -> &[u8] {
    let start = value
        .iter()
        .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
        .count();
    &value[start..]
}

fn after_token(value: &[u8]) -> Option<&[u8]> {
    let length = value.iter().take_while(|byte| is_token_byte(byte)).count();
    (length != 0).then_some(&value[length..])
}

fn after_quoted_string(value: &[u8]) -> Option<&[u8]> {
    let mut escaped = false;
    for (index, byte) in value.iter().copied().enumerate() {
        match byte {
            b'"' if !escaped => return Some(&value[index + 1..]),
            b'\t' | 0x20..=0x7e | 0x80..=0xff => escaped = byte == b'\\' && !escaped,
            _ => return None,
        }
    }
    None
}

fn chunk_size(line: &[u8]) -> Option<usize> {
    let digits = line
        .iter()
        .take_while(|byte| byte.is_ascii_hexdigit())
        .count();
    let size = usize::from_str_radix(std::str::from_utf8(&line[..digits]).ok()?, 16).ok()?;
    let mut rest = &line[digits..];
    while !rest.is_empty() {
        let extension = after_ows(rest).strip_prefix(b";")?;
        rest = after_token(after_ows(extension))?;
        if let Some(value) = after_ows(rest).strip_prefix(b"=") {
            let value = after_ows(value);
            rest = match value.strip_prefix(b"\"") {
                Some(quoted) => after_quoted_string(quoted)?,
                None => after_token(value)?,
            };
        }
    }
    Some(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_fragmented_chunks_and_leaves_the_next_request() -> Result<()> {
        let bytes = b"\r\nPOST /v1/responses HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n\
                      2 ; part=\"a;\\\"b\"\r\nhe\r\n3\r\nllo\r\n0\r\nX-Note: done\r\n\r\n\
                      GET /v1/models HTTP/1.0\r\nConnection: keep-alive, close\r\n\r\n";
        let (sender, receiver) = mpsc::channel(bytes.len());
        for byte in bytes.chunks(1) {
            sender.send(Bytes::from_static(byte)).await?;
        }
        let mut input = Input::new(receiver);
        let head = input.head().await.map_err(|status| anyhow!("{status}"))?;
        assert_eq!(head.request.uri().path(), "/v1/responses");
        assert!(head.keep_alive);
        let body = input
            .body(
                head.framing,
                head.expect_continue,
                crate::gateway::BODY_LIMIT,
                &mut tokio::io::sink(),
            )
            .await?;
        assert_eq!(body, "hello");
        let next = input.head().await.map_err(|status| anyhow!("{status}"))?;
        assert_eq!(next.request.uri().path(), "/v1/models");
        assert_eq!(next.request.version(), Version::HTTP_10);
        assert!(!next.keep_alive);
        Ok(())
    }

    #[tokio::test]
    async fn keeps_gateway_status_codes_for_invalid_request_heads() -> Result<()> {
        let cases = [
            ("GET / HTTP/1.1\r\n\r\n".to_owned(), StatusCode::BAD_REQUEST),
            (
                "GET / HTTP/1.1\r\nHost: localhost\r\nExpect: other\r\n\r\n".to_owned(),
                StatusCode::EXPECTATION_FAILED,
            ),
            (
                "GET / HTTP/2.0\r\nHost: localhost\r\n\r\n".to_owned(),
                StatusCode::HTTP_VERSION_NOT_SUPPORTED,
            ),
            (
                "GET / HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: gzip, chunked\r\n\r\n"
                    .to_owned(),
                StatusCode::NOT_IMPLEMENTED,
            ),
            (
                format!(
                    "GET / HTTP/1.1\r\nHost: localhost\r\n{}\r\n",
                    "X-Note: a\r\n".repeat(FIELD_LIMIT)
                ),
                StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
            ),
            (
                format!(
                    "GET /{} HTTP/1.1\r\nHost: localhost\r\n\r\n",
                    "x".repeat(HEAD_LIMIT)
                ),
                StatusCode::URI_TOO_LONG,
            ),
        ];
        for (request, status) in cases {
            let (sender, receiver) = mpsc::channel(1);
            sender.send(Bytes::from(request)).await?;
            assert_eq!(Input::new(receiver).head().await.err(), Some(status));
        }
        Ok(())
    }
}
