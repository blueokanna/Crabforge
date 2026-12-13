//! Incremental reads for long-lived gateway and adapter responses. Courierust
//! determines framing and validates headers before any payload is exposed.
use anyhow::{Result, ensure};
use courierust::{
    courierust_h1::{self as h1, BodyLen},
    courierust_http::{Method, Response},
    courierust_io::{BufReader, Read},
};
use std::io::{self, BufRead};

pub struct Payload<R> {
    input: BufReader<R>,
    framing: BodyLen,
    remaining: usize,
    started: bool,
    eof_delimited: bool,
}

pub fn receive<R: Read>(transport: R, method: &Method) -> Result<(Response, Payload<R>)> {
    let mut input = BufReader::new(transport, 16 * 1024);
    for _ in 0..=32 {
        let (status, version) = h1::parse_status_line(&input.read_until(b'\n', 8192)?)?;
        let headers = h1::read_headers(&mut input)?;
        ensure!(
            status.as_u16() != 101,
            "unsupported upstream protocol switch"
        );
        if status.is_informational() {
            continue;
        }
        let framing = h1::body_length(&headers, Some(method), Some(status))?;
        let eof_delimited = framing == BodyLen::None
            && *method != Method::HEAD
            && !matches!(status.as_u16(), 204 | 304);
        let remaining = match framing {
            BodyLen::Length(n) => n,
            _ if eof_delimited => usize::MAX,
            _ => 0,
        };
        let mut response = Response::new(status);
        response.headers = headers;
        response.version = version;
        return Ok((
            response,
            Payload {
                input,
                framing,
                remaining,
                started: false,
                eof_delimited,
            },
        ));
    }
    anyhow::bail!("too many interim upstream responses")
}

impl<R: Read> Payload<R> {
    pub fn complete(&self) -> bool {
        !self.eof_delimited
            && self.framing != BodyLen::Chunked
            && self.remaining == 0
            && self.input.buffered() == 0
    }
}
impl<R: Read> BufRead for Payload<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.remaining == 0 {
            if self.framing != BodyLen::Chunked {
                return Ok(&[]);
            }
            if self.started && self.input.read_exact(2).map_err(io::Error::other)? != b"\r\n" {
                return Err(io::Error::other("invalid upstream chunk terminator"));
            }
            let line = self
                .input
                .read_until(b'\n', 1024)
                .map_err(io::Error::other)?;
            self.remaining = line
                .strip_suffix(b"\r\n")
                .and_then(chunk_size)
                .ok_or_else(|| io::Error::other("invalid upstream chunk size"))?;
            self.started = true;
            if self.remaining == 0 {
                h1::read_headers(&mut self.input).map_err(io::Error::other)?;
                self.framing = BodyLen::None;
                return Ok(&[]);
            }
        }
        let data = self.input.fill_buf().map_err(io::Error::other)?;
        if data.is_empty() && !self.eof_delimited {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "incomplete upstream response",
            ));
        }
        Ok(&data[..data.len().min(self.remaining)])
    }
    fn consume(&mut self, n: usize) {
        let n = n.min(self.remaining).min(self.input.buffered());
        self.remaining -= n;
        self.input.consume(n);
    }
}
impl<R: Read> io::Read for Payload<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let data = self.fill_buf()?;
        let n = buf.len().min(data.len());
        buf[..n].copy_from_slice(&data[..n]);
        self.consume(n);
        Ok(n)
    }
}

pub fn is_token_byte(byte: &u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(byte)
}

pub fn after_ows(value: &[u8]) -> &[u8] {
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

pub fn chunk_size(line: &[u8]) -> Option<usize> {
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
    use courierust::courierust_io::SliceReader;
    use std::io::Read as _;

    #[test]
    fn interim_responses_and_chunk_extensions_do_not_enter_the_body() -> Result<()> {
        let input=b"HTTP/1.1 103 Early Hints\r\nLink: </unused>\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3;name=\"a;b\"\r\none\r\n3\r\ntwo\r\n0\r\nX-Digest: value\r\n\r\n";
        let (head, mut body) = receive(SliceReader::new(input), &Method::GET)?;
        assert!(!head.headers.contains_key("link"));
        let mut data = String::new();
        body.read_to_string(&mut data)?;
        assert_eq!(data, "onetwo");
        assert!(body.complete());
        Ok(())
    }

    #[test]
    fn partial_bodies_and_trailing_bytes_are_never_reused() -> Result<()> {
        for raw in [
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\naXX0\r\n\r\n",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n0\r\n",
        ] {
            let (_, mut body) = receive(SliceReader::new(raw.as_bytes()), &Method::GET)?;
            assert!(body.read_to_end(&mut Vec::new()).is_err());
            assert!(!body.complete());
        }
        for raw in [
            "HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\naextra",
            "HTTP/1.1 200 OK\r\n\r\na",
        ] {
            let (_, mut body) = receive(SliceReader::new(raw.as_bytes()), &Method::GET)?;
            let mut data = Vec::new();
            body.read_to_end(&mut data)?;
            assert_eq!(data, b"a");
            assert!(!body.complete());
        }
        Ok(())
    }
}
