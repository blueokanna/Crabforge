use crate::exchange::Response;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use courierust::{
    courierust_h1::read_headers,
    courierust_io::{BufReader, SliceReader},
};
use memchr::memmem;
use url::Url;

pub(crate) mod ark;
pub(crate) mod dashscope;
pub(crate) mod minimax;
pub(crate) mod modelscope;
pub(crate) mod speech;
pub(crate) mod video;

struct Field {
    name: String,
    filename: Option<String>,
    mime: Option<String>,
    head: Bytes,
    value: Bytes,
}

impl Field {
    fn image_reference(&self) -> Result<String> {
        if let Some(mime) = image_type(&self.value) {
            return Ok(format!(
                "data:{mime};base64,{}",
                STANDARD.encode(&self.value)
            ));
        }
        ensure!(self.filename.is_none(), "unrecognized image file");
        Ok(image_source(std::str::from_utf8(&self.value)?.trim())?.to_owned())
    }
}

fn image_reference(value: &nextjson::Value) -> Result<&str> {
    let link = value.get("image_url").unwrap_or(value);
    let raw = link
        .as_str()
        .or_else(|| link.get("url").and_then(nextjson::Value::as_str));
    image_source(raw.context("expected an image URL or data URL")?)
}

pub(crate) enum Reply {
    GeminiSpeech(speech::AudioFormat),
    DashScopeImage { inline: bool },
    DashScopeAudio(dashscope::audio::Reply),
    MiniMaxImage(minimax::ImageFormat),
}

impl Reply {
    pub(crate) async fn convert(
        self,
        upstream: Response,
        source: &Url,
        client: &crate::gateway::lanes::Client<'_>,
    ) -> Result<Response> {
        match self {
            Self::GeminiSpeech(format) => format.reply(upstream).await,
            Self::DashScopeImage { inline } => {
                dashscope::image_reply(upstream, inline, source, client).await
            }
            Self::DashScopeAudio(format) => format.convert(upstream, source, client).await,
            Self::MiniMaxImage(format) => format.reply(upstream).await,
        }
    }
}

pub(crate) fn image_source(raw: &str) -> Result<&str> {
    if let Some((mime, content)) = raw
        .strip_prefix("data:")
        .and_then(|raw| raw.split_once(";base64,"))
    {
        // Check the entire encoding without retaining a second image. Each
        // non-final block ends on a quartet and must not contain padding.
        let mut buffer = [0; 3072];
        let mut blocks = content.as_bytes().chunks(4096).peekable();
        ensure!(blocks.peek().is_some(), "empty base64 image");
        let mut first = true;
        while let Some(block) = blocks.next() {
            let engine = if blocks.peek().is_some() {
                &base64::engine::general_purpose::STANDARD_NO_PAD
            } else {
                &STANDARD
            };
            let len = engine
                .decode_slice(block, &mut buffer)
                .context("invalid base64 image")?;
            if first {
                ensure!(
                    image_type(&buffer[..len]) == Some(mime),
                    "invalid data URL image type"
                );
                first = false;
            }
        }
    } else {
        asset_url(raw).context("invalid image URL")?;
    }
    Ok(raw)
}

fn asset_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

pub(crate) fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

pub(crate) struct Upload {
    pub model: String,
    pub content_type: String,
    delimiter: String,
    fields: Vec<Field>,
}

// mailparse folds repeated parameters into a map. Reject ambiguous input
// before forwarding the original headers to a provider with different rules.
fn check_parameters(header: &str, parsed: usize) -> Result<()> {
    let mut quoted = false;
    let mut escaped = false;
    let mut count = 0;
    for byte in header.bytes() {
        if escaped {
            escaped = false;
        } else if quoted && byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            quoted = !quoted;
        } else if !quoted && byte == b';' {
            count += 1;
        }
    }
    ensure!(!quoted && count == parsed, "ambiguous multipart parameters");
    Ok(())
}

impl Upload {
    pub async fn parse(content_type: &str, bytes: Bytes) -> Result<Self> {
        let media = mailparse::parse_content_type(content_type);
        check_parameters(content_type, media.params.len())?;
        let boundary = media
            .params
            .get("boundary")
            .context("missing multipart boundary")?;
        ensure!(
            media.mimetype == "multipart/form-data"
                && (1..=70).contains(&boundary.len())
                && !boundary.ends_with(' ')
                && boundary
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"'()+_,-./:=? ".contains(&b)),
            "invalid multipart boundary"
        );
        let delimiter = format!("--{boundary}");
        let marker = format!("\r\n{delimiter}");
        let finder = memmem::Finder::new(marker.as_bytes());
        ensure!(
            bytes.starts_with(delimiter.as_bytes()),
            "missing opening multipart boundary"
        );
        let mut cursor = delimiter.len();
        let mut fields = Vec::new();
        let mut model = None;
        loop {
            if let Some(tail) = bytes[cursor..].strip_prefix(b"--") {
                ensure!(
                    tail.is_empty() || tail.starts_with(b"\r\n"),
                    "invalid closing multipart boundary"
                );
                break;
            }
            ensure!(fields.len() < 128, "too many multipart fields");
            ensure!(
                bytes[cursor..].starts_with(b"\r\n"),
                "invalid multipart delimiter"
            );
            cursor += 2;
            let block = &bytes[cursor..bytes.len().min(cursor + 16 * 1024)];
            let end = memmem::find(block, b"\r\n\r\n").context("invalid multipart headers")? + 4;
            let mut reader = BufReader::new(SliceReader::new(&block[..end]), end);
            let headers = read_headers(&mut reader)?;
            ensure!(
                reader.buffered() == 0
                    && headers.get_all("content-disposition").count() == 1
                    && headers.get_all("content-type").count() <= 1,
                "ambiguous multipart headers"
            );
            let disposition = headers
                .get("content-disposition")
                .context("missing content disposition")?
                .to_str()?;
            let mut form = mailparse::parse_content_disposition(disposition);
            check_parameters(disposition, form.params.len())?;
            ensure!(
                form.disposition == mailparse::DispositionType::FormData,
                "expected a form field"
            );
            let name = form
                .params
                .remove("name")
                .context("missing multipart field name")?;
            let filename = form.params.remove("filename");
            let mime = headers
                .get("content-type")
                .map(|value| value.to_str().map(str::to_owned))
                .transpose()?;
            let mut head = if fields.is_empty() {
                delimiter.clone()
            } else {
                marker.clone()
            };
            head.push_str("\r\nContent-Disposition: ");
            head.push_str(disposition);
            if let Some(mime) = &mime {
                head.push_str("\r\nContent-Type: ");
                head.push_str(mime);
            }
            head.push_str("\r\n\r\n");
            cursor += end;
            let next = finder
                .find_iter(&bytes[cursor..])
                .map(|i| cursor + i)
                .find(|&i| {
                    let suffix = &bytes[i + marker.len()..];
                    suffix.starts_with(b"\r\n") || suffix == b"--" || suffix.starts_with(b"--\r\n")
                })
                .context("missing closing multipart boundary")?;
            let value = bytes.slice(cursor..next);
            cursor = next + marker.len();
            if name == "model" {
                ensure!(
                    model.is_none() && filename.is_none() && value.len() <= 512,
                    "expected one text model field"
                );
                model = Some(std::str::from_utf8(&value)?.to_owned());
            }
            fields.push(Field {
                name,
                filename,
                mime,
                head: head.into(),
                value,
            });
        }
        Ok(Self {
            model: model.context("missing multipart model field")?,
            content_type: content_type.to_owned(),
            delimiter,
            fields,
        })
    }

    pub fn body(&self, model: &str) -> Result<Vec<Bytes>> {
        ensure!(
            !model.lines().any(|line| line.starts_with(&self.delimiter)),
            "multipart boundary in destination model"
        );
        let mut parts = Vec::with_capacity(2 * self.fields.len() + 1);
        for field in &self.fields {
            parts.push(field.head.clone());
            parts.push(if field.name == "model" {
                Bytes::copy_from_slice(model.as_bytes())
            } else {
                field.value.clone()
            });
        }
        parts.push(format!("\r\n{}--\r\n", self.delimiter).into());
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: &str = "multipart/form-data; boundary=part";
    const BODY: &str = concat!(
        "--part\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nlocal/m\r\n",
        "--part\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a;b\"\r\n\r\n",
        "data\r\n--part--suffix\r\n--part--\r\n"
    );

    #[tokio::test]
    async fn multipart_rewrites_only_the_model_and_preserves_boundary_lookalikes() -> Result<()> {
        let upload = Upload::parse(TYPE, BODY.into()).await?;
        assert_eq!(upload.fields[1].filename.as_deref(), Some("a;b"));
        assert_eq!(
            upload.body("wire/m")?.concat(),
            BODY.replace("local/m", "wire/m").as_bytes()
        );
        assert!(upload.body("wire/m\r\n--part").is_err());
        Ok(())
    }

    #[tokio::test]
    async fn multipart_rejects_ambiguous_fields_and_incomplete_uploads() {
        let duplicate = format!("{TYPE}; BOUNDARY=part");
        assert!(Upload::parse(&duplicate, BODY.into()).await.is_err());
        for input in [
            BODY.replace("name=\"model\"", "name=other; NAME=\"model\""),
            BODY.replace("name=\"file\"; filename=\"a;b\"", "name=model"),
            BODY.trim_end_matches("--part--\r\n").to_owned(),
        ] {
            assert!(Upload::parse(TYPE, input.into()).await.is_err());
        }
    }
}
