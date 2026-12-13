use super::{Choice, IMAGE_API, Kind, RESULT, video, vision};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use nextjson::{Map, Value, json};

const QUALITY: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "auto"];
const COMPLEXITY: [&str; 3] = ["low", "medium", "high"];
const BACKGROUND: [&str; 3] = ["transparent", "opaque", "auto"];
const RESOLUTION: [&str; 4] = ["1K", "2K", "4K", "auto"];

pub(super) fn tool(kind: Kind, choices: &[Choice<'_>], local: bool) -> Value {
    let mut model =
        json!({"type":"string","description":"A generation model or group from this gateway"});
    if choices.len() <= 40 {
        model.as_object_mut().unwrap().insert(
            "enum".into(),
            json!(choices.iter().map(|m| m.public).collect::<Vec<_>>()),
        );
    } else {
        let examples = choices
            .iter()
            .take(3)
            .map(|c| c.public)
            .collect::<Vec<_>>()
            .join(", ");
        model.as_object_mut().unwrap().insert(
            "description".into(),
            json!(format!(
                "Choose one of {} available routes, including {examples}.",
                choices.len()
            )),
        );
    }
    let mut required = vec!["prompt"];
    if choices[0].default {
        model
            .as_object_mut()
            .unwrap()
            .insert("default".into(), json!(choices[0].public));
    } else {
        required.push("model");
    }
    let image = json!({"type":"string","description":if local {"HTTP(S) URL, base64 image data URL or absolute local file"} else {"HTTP(S) URL or base64 image data URL"}});
    let mut properties = json!({"prompt":{"type":"string","minLength":1},"model":model,"size":{"type":"string","description":"Dimensions such as 1280x720 or aspect ratio such as 16:9"},"reference_images":{"type":"array","maxItems":16,"items":image}});
    let fields = properties.as_object_mut().unwrap();
    let description = match kind {
        Kind::Image => {
            fields.insert(
                "n".into(),
                json!({"type":"integer","minimum":1,"maximum":4,"default":1}),
            );
            for (key, values) in [
                ("quality", &QUALITY[..]),
                ("complexity", &COMPLEXITY[..]),
                ("background", &BACKGROUND[..]),
                ("resolution", &RESOLUTION[..]),
            ] {
                fields.insert(key.into(), json!({"type":"string","enum":values}));
            }
            "Generate an image or edit reference images. Use the same gateway credential to download results. If pending, call generation_result with the returned ID."
        }
        Kind::Video => {
            fields.insert(
                "seconds".into(),
                json!({"type":"integer","minimum":1,"maximum":15}),
            );
            fields.insert("image".into(), image);
            "Generate a video, optionally from a first frame. Download it with the same gateway credential. If pending, call generation_result with the returned ID."
        }
    };
    json!({"name":kind.tool(),"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false,"openWorldHint":true,"idempotentHint":false}})
}

pub(super) fn result_tool() -> Value {
    json!({"name":RESULT,"description":"Wait up to 20 seconds for a generation job. Repeat with the same ID while pending.","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"openWorldHint":false}})
}

fn integer(value: &Value) -> Option<u64> {
    crate::json::unsigned(value).or_else(|| value.as_str()?.trim().parse().ok())
}

fn size(value: &str) -> bool {
    let dimension = |part: &str| part.parse::<u16>().is_ok_and(|n| n > 0);
    value == "auto"
        || value
            .split_once(['x', 'X', ':'])
            .is_some_and(|(w, h)| dimension(w) && dimension(h))
}

pub(super) fn prepare(
    kind: Kind,
    route: String,
    mut args: Map,
    local: bool,
    mask: bool,
) -> Result<(&'static str, Bytes)> {
    let mut request = Map::new();
    let prompt = args.remove("prompt").context("Missing prompt")?;
    let prompt = prompt
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64 * 1024)
        .context("Invalid prompt")?;
    request.insert("model".into(), Value::String(route));
    let prompt = if mask {
        crate::redaction::masked_text(prompt).into_owned()
    } else {
        prompt.to_owned()
    };
    request.insert("prompt".into(), Value::String(prompt));
    args.remove("model");
    if let Some(value) = args.remove("size") {
        ensure!(value.as_str().is_some_and(size), "Invalid size");
        request.insert("size".into(), value);
    }
    let mut total = 0;
    let mut source = |value: Value| -> Result<Value> {
        let Value::String(raw) = value else {
            anyhow::bail!("Invalid reference")
        };
        let mut src = vision::source(raw, local)?;
        if !src.starts_with("data:") {
            src = super::super::web::public_url(url::Url::parse(&src)?, mask)?.into();
        }
        total += src.len();
        ensure!(total <= vision::FRAME, "Reference limit exceeded");
        let mut row = Map::new();
        row.insert("image_url".into(), Value::String(src));
        Ok(Value::Object(row))
    };
    let mut path = IMAGE_API;
    if kind == Kind::Image {
        let n = args.remove("n").unwrap_or_else(|| json!(1));
        ensure!(
            crate::json::unsigned(&n).is_some_and(|n| (1..=4).contains(&n)),
            "Invalid image count"
        );
        request.insert("n".into(), n);
        // GPT Image always returns base64 and rejects response_format. Let
        // each adapter select its native format after group resolution.
        for (key, choices) in [
            ("quality", &QUALITY[..]),
            ("complexity", &COMPLEXITY[..]),
            ("background", &BACKGROUND[..]),
            ("resolution", &RESOLUTION[..]),
        ] {
            if let Some(value) = args.remove(key) {
                ensure!(
                    value.as_str().is_some_and(|s| choices.contains(&s)),
                    "Invalid image option"
                );
                if key != "resolution" || value.as_str() != Some("auto") {
                    request.insert(key.into(), value);
                }
            }
        }
    } else {
        path = video::CREATE;
        if let Some(value) = args.remove("seconds") {
            let seconds = integer(&value)
                .filter(|s| (1..=15).contains(s))
                .context("Invalid duration")?;
            request.insert("seconds".into(), json!(seconds.to_string()));
        }
        if let Some(image) = args.remove("image") {
            request.insert("input_reference".into(), source(image)?);
        }
    }
    if let Some(value) = args.remove("reference_images") {
        let Value::Array(images) = value else {
            anyhow::bail!("Invalid references")
        };
        ensure!(images.len() <= 16, "Too many references");
        if !images.is_empty() {
            let key = if kind == Kind::Image {
                path = "images/edits";
                "images"
            } else {
                "reference_images"
            };
            request.insert(
                key.into(),
                Value::Array(images.into_iter().map(source).collect::<Result<_>>()?),
            );
        }
    }
    ensure!(args.is_empty(), "Unknown argument");
    let bytes = nextjson::to_vec(&Value::Object(request)).map_err(anyhow::Error::msg)?;
    ensure!(bytes.len() <= vision::FRAME, "Request too large");
    Ok((path, bytes.into()))
}
