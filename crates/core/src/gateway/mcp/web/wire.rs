//! Validate search envelopes before forwarding requests or acting on a
//! refusal. Decoded objects alone cannot distinguish repeated fields.
use super::REPLY_LIMIT;
use crate::gateway::mcp::SMALL_FRAME;
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use nextjson::{Decoder, Value, Write};
use std::ops::Range;

struct Buffer<const LIMIT: usize>(Vec<u8>);

impl<const LIMIT: usize> Write for Buffer<LIMIT> {
    fn write_all(&mut self, bytes: &[u8]) -> nextjson::Result<()> {
        if bytes.len() > LIMIT - self.0.len() {
            return Err(nextjson::Error::custom("Search JSON exceeds size limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(())
    }
}

// Bounds include escaping and the unmodified portions of the envelope.
pub(super) fn encode_output(prefix: &[u8], text: &str, suffix: &[u8]) -> Result<Bytes> {
    let minimum = prefix.len() + text.len() + 2 + suffix.len();
    ensure!(minimum <= REPLY_LIMIT, "Search reply exceeds 2 MiB");
    let mut reply = Buffer::<REPLY_LIMIT>(Vec::with_capacity(minimum));
    reply.0.extend_from_slice(prefix);
    nextjson::to_writer(&mut reply, text).map_err(anyhow::Error::msg)?;
    reply.write_all(suffix).map_err(anyhow::Error::msg)?;
    Ok(reply.0.into())
}

struct Document<'a> {
    bytes: &'a [u8],
    decoder: Decoder<'a>,
    masked: Option<Buffer<SMALL_FRAME>>,
    copied: usize,
}

impl Document<'_> {
    fn literal(&self, start: usize) -> Range<usize> {
        let end = self.decoder.save().pos();
        let len = self.bytes[start..end].trim_ascii_start().len();
        end - len..end
    }

    fn visit(&mut self, v: &Value, find: Option<&str>) -> nextjson::Result<Option<Range<usize>>> {
        let mut range = None;
        match v {
            Value::Object(fields) => {
                self.decoder.begin_object()?;
                let mut count = 0;
                while let Some(key) = self.decoder.object_key()? {
                    count += 1;
                    let start = self.decoder.save().pos();
                    let child = fields
                        .get(key.as_ref())
                        .ok_or_else(|| nextjson::Error::custom("ambiguous JSON object"))?;
                    self.visit(child, None)?;
                    if find == Some(key.as_ref()) {
                        // The model is excluded from masking. Only edits before
                        // this literal can move it in the outgoing request.
                        let raw = self.literal(start);
                        if raw.start < self.copied {
                            return Err(nextjson::Error::custom("ambiguous search field"));
                        }
                        let shift = self.masked.as_ref().map_or(0, |out| out.0.len());
                        range =
                            Some(raw.start - self.copied + shift..raw.end - self.copied + shift);
                    }
                    if !self.decoder.object_entry_sep()? {
                        break;
                    }
                }
                self.decoder.end_object()?;
                if count != fields.len() {
                    return Err(nextjson::Error::custom("duplicate JSON field"));
                }
            }
            Value::Array(items) => {
                self.decoder.begin_array()?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 && !self.decoder.array_entry_sep()? {
                        return Err(nextjson::Error::custom("invalid JSON array"));
                    }
                    self.visit(item, None)?;
                }
                self.decoder.end_array()?;
            }
            Value::String(text) if self.masked.is_some() => {
                let start = self.decoder.save().pos();
                if self.decoder.string()?.as_ref() != text {
                    let literal = self.literal(start);
                    let out = self.masked.as_mut().unwrap();
                    out.write_all(&self.bytes[self.copied..literal.start])?;
                    nextjson::to_writer(out, text)?;
                    self.copied = literal.end;
                }
            }
            _ => self.decoder.skip_value()?,
        }
        Ok(range)
    }
}

fn document(bytes: &[u8], masked: bool) -> Document<'_> {
    Document {
        bytes,
        decoder: Decoder::new(bytes),
        masked: masked.then(|| Buffer(Vec::with_capacity(bytes.len()))),
        copied: 0,
    }
}

// Only error envelopes can trigger a new provider through a quota code.
// Avoid a second pass on ordinary successful model and service replies.
pub(in crate::gateway::mcp) fn search_reply(bytes: &[u8]) -> Option<Value> {
    let value = crate::json::bounded_value(bytes)?;
    if value.get("error").is_some_and(Value::is_object) {
        let mut doc = document(bytes, false);
        doc.visit(&value, None).ok()?;
        doc.decoder.end().ok()?;
    }
    Some(value)
}

// nextjson keeps the last value for each name. Compare every object with
// its decoded field count, including escaped names and objects in arrays.
pub(super) fn checked_member(
    bytes: Bytes,
    value: &Value,
    name: &str,
    masked: bool,
) -> Result<(Bytes, Range<usize>)> {
    let mut doc = document(&bytes, masked);
    let range = doc
        .visit(value, Some(name))
        .map_err(anyhow::Error::msg)?
        .context("Missing search field")?;
    doc.decoder.end().map_err(anyhow::Error::msg)?;
    if let Some(mut out) = doc.masked {
        out.write_all(&bytes[doc.copied..])
            .map_err(anyhow::Error::msg)?;
        return Ok((out.0.into(), range));
    }
    Ok((bytes, range))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_and_metadata_share_the_reply_limit() -> Result<()> {
        let text = "\n".repeat((REPLY_LIMIT - 4) / 2);
        assert_eq!(encode_output(b"[", &text, b"]")?.len(), REPLY_LIMIT);
        assert!(encode_output(b"[", &text, b"] ").is_err());
        Ok(())
    }
}
