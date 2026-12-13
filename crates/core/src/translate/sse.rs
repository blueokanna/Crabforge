use anyhow::{Result, anyhow};
use async_stream::try_stream;
use courierust::courierust_http::HeaderMap;
use futures_util::{Stream, StreamExt};

pub(crate) fn is_event_stream(headers: &HeaderMap) -> bool {
    headers
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.split(';').next())
        .is_some_and(|h| h.trim().eq_ignore_ascii_case("text/event-stream"))
}

#[derive(Default)]
pub(crate) struct Parser {
    line: Vec<u8>,
    name: String,
    data: String,
    after_cr: bool,
    started: bool,
}

impl Parser {
    /// Split before decoding so a multibyte code point can span HTTP chunks.
    pub(crate) fn push(&mut self, byte: u8) -> Result<Option<(String, String)>> {
        if self.after_cr && byte == b'\n' {
            self.after_cr = false;
            return Ok(None);
        }
        self.after_cr = byte == b'\r';
        if !matches!(byte, b'\r' | b'\n') {
            if self.line.len() + self.data.len() >= 2 * 1024 * 1024 {
                return Err(anyhow!("SSE frame exceeds 2 MiB"));
            }
            self.line.push(byte);
            return Ok(None);
        }
        let mut line = self.line.as_slice();
        if !self.started {
            self.started = true;
            line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        }
        if line.is_empty() {
            self.line.clear();
            let name = std::mem::take(&mut self.name);
            return Ok(self
                .data
                .pop()
                .map(|_| (name, std::mem::take(&mut self.data))));
        }
        if line == b"data" {
            self.data.push('\n');
        } else if let Some(value) = line.strip_prefix(b"data:") {
            self.data.push_str(std::str::from_utf8(
                value.strip_prefix(b" ").unwrap_or(value),
            )?);
            self.data.push('\n');
        } else if let Some(value) = line.strip_prefix(b"event:") {
            self.name =
                String::from_utf8_lossy(value.strip_prefix(b" ").unwrap_or(value)).into_owned();
        }
        self.line.clear();
        Ok(None)
    }

    pub(crate) fn finish(self) -> Result<()> {
        if !self.line.is_empty() || !self.data.is_empty() {
            return Err(anyhow!("incomplete SSE frame"));
        }
        Ok(())
    }
}

pub(crate) fn data<E>(
    chunks: impl Stream<Item = Result<bytes::Bytes, E>> + Unpin,
) -> impl Stream<Item = Result<String>>
where
    E: Into<anyhow::Error> + Send + Sync + 'static,
{
    data_with_limit(chunks, 16 * 1024 * 1024usize)
}

pub(crate) fn data_with_limit<E>(
    mut chunks: impl Stream<Item = Result<bytes::Bytes, E>> + Unpin,
    mut limit: impl std::borrow::BorrowMut<usize>,
) -> impl Stream<Item = Result<String>>
where
    E: Into<anyhow::Error> + Send + Sync + 'static,
{
    try_stream! {
        let mut parser = Parser::default();
        // Bound the wire input, including comments, event names and blank
        // lines. A terminator within the limit can still end a large chunk.
        let remaining = limit.borrow_mut();
        while let Some(chunk) = chunks.next().await {
            let chunk = chunk.map_err(Into::into)?;
            let available = (*remaining).min(chunk.len());
            *remaining -= available;
            for &byte in chunk.iter().take(available) {
                if let Some((_, data)) = parser.push(byte)? {
                    yield data;
                }
            }
            if available < chunk.len() {Err(anyhow!("translated stream exceeds 16 MiB"))?;}
        }
        parser.finish()?;
    }
}
