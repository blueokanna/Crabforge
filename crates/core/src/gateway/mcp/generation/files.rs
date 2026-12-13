use super::{Access, Gateway, Output, Policy, result};
use anyhow::{Context, Result, ensure};
use axum_core::{body::Body, response::Response};
use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use http::{Request, header};
use http_body_util::{BodyExt, Limited};
use nextjson::{Value, json};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    sync::{Arc, Mutex},
};

const FILE: usize = 20 * 1024 * 1024;
const INLINE: usize = 5 * 1024 * 1024;

pub(super) struct Image {
    file: Mutex<File>,
    pub(super) mime: &'static str,
    pub(super) len: usize,
}

impl Image {
    fn save(bytes: &[u8]) -> Result<Arc<Self>> {
        ensure!(bytes.len() <= FILE, "Image too large");
        let mime = crate::media::image_type(bytes).context("Unsupported image")?;
        let mut file = tempfile::tempfile()?;
        file.write_all(bytes)?;
        Ok(Arc::new(Self {
            file: Mutex::new(file),
            mime,
            len: bytes.len(),
        }))
    }

    fn read(&self, offset: usize, len: usize) -> std::io::Result<Bytes> {
        let mut file = self.file.lock().unwrap_or_else(|e| e.into_inner());
        file.seek(SeekFrom::Start(offset as u64))?;
        let mut bytes = vec![0; len];
        file.read_exact(&mut bytes)?;
        Ok(bytes.into())
    }

    pub(super) fn stream(
        self: Arc<Self>,
        permit: tokio::sync::OwnedSemaphorePermit,
        job: Arc<super::Job>,
        gw: Arc<Gateway>,
        access: Arc<Access>,
        network: bool,
    ) -> Response {
        let response = http::Response::builder()
            .header(header::CONTENT_TYPE, self.mime)
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::CONTENT_LENGTH, self.len)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
        // Independent cursors allow parallel readers without copying the
        // entire image into each response or holding a lock across I/O waits.
        let mut checked = tokio::time::Instant::now();
        let body = Body::from_stream(async_stream::stream! {
            let _permit = permit;
            let mut offset = 0;
            while offset < self.len {
                // A slow or paused download can outlive its job or credential.
                if checked.elapsed() >= std::time::Duration::from_secs(1) {
                    if !job.current(&gw,&access,network).await {
                        yield Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
                        break;
                    }
                    checked=tokio::time::Instant::now();
                }
                if job.cancel.is_cancelled() || gw.mcp.shutdown.is_cancelled() {
                    yield Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
                    break;
                }
                let reader = self.clone();
                let len = (self.len - offset).min(128 * 1024);
                let chunk = tokio::task::spawn_blocking(move || reader.read(offset,len)).await
                    .unwrap_or_else(|e| Err(std::io::Error::other(e)));
                let failed = chunk.is_err();
                yield chunk;
                if failed {break;}
                offset += len;
            }
        });
        response.body(body).expect("validated image metadata")
    }
}

async fn download(gw: &Gateway, raw: &str) -> Result<Bytes> {
    // Use the public resolver on the actual connection, omit credentials
    // and never follow an upstream redirect to another destination.
    let url = super::super::web::public_url(url::Url::parse(raw)?, false)?;
    let client = gw
        .mcp
        .public_web
        .get_or_init(crate::upstream::ForwardClient::public_web);
    let request = Request::get(url.as_str())
        .header(header::ACCEPT, "image/*")
        .body(vec![])?;
    let response = client.send(request).await?;
    ensure!(
        response.status() == http::StatusCode::OK,
        "Image not available"
    );
    Ok(Limited::new(response.into_body(), FILE)
        .collect()
        .await
        .map_err(|_| anyhow::anyhow!("Image too large"))?
        .to_bytes())
}

pub(super) async fn images(
    gw: &Gateway,
    access: &Access,
    policy: Policy<'_>,
    mut data: Value,
) -> Result<Output> {
    let Some(Value::Array(rows)) = data.as_object_mut().and_then(|m| m.remove("data")) else {
        anyhow::bail!("Missing images")
    };
    ensure!((1..=4).contains(&rows.len()), "Invalid image count");
    let mut images = Vec::new();
    for mut row in rows {
        let Some(fields) = row.as_object_mut() else {
            continue;
        };
        let saved = if let Some(Value::String(encoded)) = fields
            .remove("b64_json")
            .filter(|v| v.as_str().is_some_and(|s| !s.is_empty()))
        {
            tokio::task::spawn_blocking(move || Image::save(&STANDARD.decode(encoded)?)).await?
        } else if let Some(raw) = fields.get("url").and_then(Value::as_str) {
            ensure!(policy.current(gw, access).await, "Generation revoked");
            let Ok(bytes) = download(gw, raw).await else {
                continue;
            };
            tokio::task::spawn_blocking(move || Image::save(&bytes)).await?
        } else {
            continue;
        };
        if let Ok(image) = saved {
            images.push(image);
        }
    }
    ensure!(!images.is_empty(), "No images returned");
    Ok(Output::Images(images))
}

pub(super) fn reply(id: &Value, images: Vec<Arc<Image>>, prefix: &str) -> Response {
    let mut text = String::from("Download with the same gateway credential within one hour.");
    let mut files = Vec::new();
    let mut content = Vec::new();
    let mut remaining = INLINE;
    for (index, image) in images.iter().enumerate() {
        let url = format!("{prefix}/{index}");
        text.push('\n');
        text.push_str(&url);
        let mut inline = false;
        if image.len <= remaining
            && let Ok(bytes) = image.read(0, image.len)
        {
            remaining -= bytes.len();
            content
                .push(json!({"type":"image","mimeType":image.mime,"data":STANDARD.encode(bytes)}));
            inline = true;
        }
        files.push(json!({"url":url,"inline":inline}));
    }
    content.insert(0, json!({"type":"text","text":text}));
    result(
        id,
        json!({"isError":false,"content":content,"_meta":{"usemagpie.ai/files":files}}),
    )
}
