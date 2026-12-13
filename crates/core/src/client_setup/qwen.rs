use super::{
    GATEWAY_KEY_ENV, ManagedLimits, ModelList, catalog_digest, gateway_url, json_object, jsonc,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value, json};
use std::{
    collections::BTreeMap,
    io::{Read, Seek},
    process::Stdio,
    time::{Duration, Instant},
};

pub(super) const KEY: &str = "${CRABFORGE_GATEWAY_KEY}";
const SHARE: &str = "autoCompactThreshold";

// A missing or broken CLI must still allow an existing profile to be edited.
// Capture into a private file so a subprocess inheriting stdout cannot hold up EOF.
pub(super) fn installed_major() -> Option<u64> {
    let mut command = crate::agents::DesktopClient::Qwen.command().ok()?;
    let mut capture = tempfile::tempfile().ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .arg("--version")
        .env_remove(GATEWAY_KEY_ENV)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(capture.try_clone().ok()?)
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if start.elapsed() < Duration::from_secs(3) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    capture.rewind().ok()?;
    let mut version = String::new();
    capture.take(4096).read_to_string(&mut version).ok()?;
    version.split_ascii_whitespace().find_map(|token| {
        semver::Version::parse(token.trim_start_matches('v'))
            .ok()
            .map(|v| v.major)
    })
}

fn section<'a>(object: &'a mut Map, key: &str) -> Result<&'a mut Map> {
    if !object.contains_key(key) {
        object.insert(key.into(), json!({}));
    }
    object
        .get_mut(key)
        .and_then(Value::as_object_mut)
        .with_context(|| format!("expected Qwen Code object {key:?}"))
}

fn share(root: &mut Map, limits: &mut ManagedLimits, desired: Option<u8>) -> Result<()> {
    let current = root.get("context").and_then(|v| v.get(SHARE));
    let pct = current.and_then(Value::as_f64).and_then(|n| {
        let percent = (n * 100.).round();
        ((1.0..=100.).contains(&percent) && (n - percent / 100.).abs() < 1e-10)
            .then_some(percent as u32)
    });
    if current.is_some() && pct.is_none()
        || !limits.update(SHARE.into(), pct, desired.map(u32::from))
    {
        return Ok(());
    }
    let context = section(root, "context")?;
    if let Some(n) = desired {
        context.insert(SHARE.into(), json!(f64::from(n) / 100.));
    } else {
        context.remove(SHARE);
        if context.is_empty() {
            root.remove("context");
        }
    }
    Ok(())
}

fn update_limit(
    settings: &mut Map,
    id: &str,
    key: &str,
    desired: Option<u32>,
    limits: &mut ManagedLimits,
) {
    let current = settings.get(key);
    let n = current
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    if current.is_some() && n.is_none() || !limits.update(format!("{key}/{id}"), n, desired) {
        return;
    }
    if let Some(n) = desired {
        settings.insert(key.into(), json!(n));
    } else {
        settings.remove(key);
    }
}

// Only values exactly representable by a generated capability can be owned.
// Keep the original JSON (including additional fields) for any manual choice.
const KINDS: [&str; 4] = ["image", "pdf", "audio", "video"];
const LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

fn capability(field: &str, bits: u32) -> Value {
    match field {
        "vision" => json!(true),
        "modalities" => Value::from(
            KINDS
                .iter()
                .enumerate()
                .filter(|(i, _)| bits & (1 << i) != 0)
                .map(|(_, kind)| ((*kind).to_owned(), json!(true)))
                .collect::<Map>(),
        ),
        _ => {
            let levels: Vec<_> = LEVELS
                .iter()
                .enumerate()
                .filter_map(|(i, level)| (bits & (1 << i) != 0).then_some(*level))
                .collect();
            if levels.is_empty() {
                json!({"modes":["enabled"]})
            } else {
                json!({"modes":["enabled"],"supportsEffort":true,"supportedEffortLevels":levels})
            }
        }
    }
}

fn update_capability(
    settings: &mut Map,
    id: &str,
    field: &str,
    desired: Option<u32>,
    limits: &mut ManagedLimits,
) {
    let key = format!("{field}/{id}");
    if let Some(old) = settings.get(field)
        && !limits
            .saved
            .get(&key)
            .is_some_and(|&bits| *old == capability(field, bits))
    {
        return;
    }
    if let Some(bits) = desired {
        limits.next.insert(key, bits);
        settings.insert(field.into(), capability(field, bits));
    } else {
        settings.remove(field);
    }
}

fn row(
    list: &ModelList<'_>,
    id: &str,
    modern: bool,
    old: Option<Value>,
    limits: &mut ManagedLimits,
) -> Result<Value> {
    let generated = old
        .as_ref()
        .is_none_or(|v| limits.generated(&catalog_digest(v)));
    let mut value = old.unwrap_or_else(|| {
        if modern {
            json!({"model":id,"displayName":id})
        } else {
            json!({"id":id,"name":id,"envKey":GATEWAY_KEY_ENV})
        }
    });
    let model = value.as_object_mut().context("invalid Qwen model")?;
    let info = list.catalog.get(id);
    let window = info.and_then(|info| info.context_window());
    let input = list
        .provider_model(id)
        .and_then(|(p, m)| p.catalog_specs.get(m)?.modalities.as_ref())
        .map_or(&[][..], |m| m.input.as_slice());
    let modes = KINDS.iter().enumerate().fold(
        u32::from(info.is_some_and(|p| p.images)),
        |bits, (i, kind)| bits | (u32::from(input.iter().any(|s| s == kind)) << i),
    );
    if modern {
        update_limit(model, id, "contextWindow", window, limits);
        let output = info
            .and_then(|info| info.max_output_tokens())
            .map(|output| {
                model
                    .get("contextWindow")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|&n| n > 0)
                    .map_or(output, |n| output.min(n))
            });
        update_limit(model, id, "maxOutputTokens", output, limits);
        let levels = list.efforts(id).fold(0u32, |bits, rank| bits | (1 << rank));
        let thinking = (levels > 1).then_some((levels >> 2) & 31);
        let vision = (modes & 1 != 0).then_some(1);
        if vision.is_some() || thinking.is_some() || model.contains_key("capabilities") {
            let caps = section(model, "capabilities")?;
            update_capability(caps, id, "vision", vision, limits);
            update_capability(caps, id, "thinking", thinking, limits);
            if caps.is_empty() {
                model.remove("capabilities");
            }
        }
    } else {
        model.insert("baseUrl".into(), json!(list.url));
        let settings = section(model, "generationConfig")?;
        update_limit(settings, id, "contextWindowSize", window, limits);
        update_capability(
            settings,
            id,
            "modalities",
            (!input.is_empty()).then_some(modes),
            limits,
        );
        if settings.is_empty() {
            model.remove("generationConfig");
        }
    }
    if generated {
        limits.remember(&catalog_digest(&value));
    }
    Ok(value)
}

fn ours(value: &Value) -> bool {
    value
        .get("baseUrl")
        .and_then(Value::as_str)
        .is_some_and(|url| gateway_url(url, "/agent/qwen/v1"))
}

pub(super) fn edit(
    source: &str,
    list: &ModelList<'_>,
    limits: &mut ManagedLimits,
    version: Option<u64>,
) -> Result<String> {
    let initial = json_object(source)?;
    let mut next = initial.clone();
    let root = next
        .as_object_mut()
        .context("expected Qwen settings object")?;
    let modern = version.map_or_else(
        || initial.get("providers").is_some_and(Value::is_object),
        |v| v >= 1,
    );
    let previous = initial
        .pointer("/model/name")
        .and_then(Value::as_str)
        .map(|s| s.strip_prefix("crabforge/").unwrap_or(s));
    let selected = list
        .selected
        .or_else(|| previous.filter(|s| list.models.iter().any(|id| id == s)))
        .unwrap_or(&list.models[0]);
    let mut legacy = Vec::new();
    let mut existing = BTreeMap::new();
    let wanted = list
        .models
        .iter()
        .map(String::as_str)
        .collect::<std::collections::HashSet<_>>();
    let mut had_legacy = false;
    if let Some(entries) = initial.pointer("/modelProviders/openai") {
        for entry in entries
            .as_array()
            .context("expected an array of Qwen Code models")?
        {
            if entry.get("envKey").and_then(Value::as_str) == Some(GATEWAY_KEY_ENV) {
                ensure!(
                    ours(entry) && entry.get("apiKey").is_none(),
                    "a Qwen Code entry uses the gateway variable with custom connection settings"
                );
                let id = entry
                    .get("id")
                    .and_then(Value::as_str)
                    .context("invalid Qwen gateway model")?;
                had_legacy = true;
                if modern || !wanted.contains(id) {
                    if !limits.generated(&catalog_digest(entry)) {
                        legacy.push(entry.clone());
                    }
                    continue;
                }
                ensure!(
                    existing.insert(id, entry.clone()).is_none(),
                    "duplicate Qwen model {id:?}"
                );
            } else {
                legacy.push(entry.clone());
            }
        }
    }
    let current = initial.pointer("/providers/crabforge");
    if let Some(provider) = current {
        ensure!(
            ours(provider) && provider.get("apiKey").and_then(Value::as_str) == Some(KEY),
            "Qwen Code's crabforge provider uses custom credentials or an unrelated endpoint"
        );
    }
    if modern {
        let mut retained = Vec::new();
        if let Some(entries) = current.and_then(|p| p.get("models")) {
            for entry in entries
                .as_array()
                .context("expected Qwen provider models")?
            {
                let id = entry
                    .get("model")
                    .and_then(Value::as_str)
                    .context("invalid Qwen provider model")?;
                if !wanted.contains(id) {
                    if !limits.generated(&catalog_digest(entry)) {
                        retained.push(entry.clone());
                    }
                    continue;
                }
                ensure!(
                    existing.insert(id, entry.clone()).is_none(),
                    "duplicate Qwen model {id:?}"
                );
            }
        }
        let provider = section(section(root, "providers")?, "crabforge")?;
        let mut rows = list
            .models
            .iter()
            .map(|id| row(list, id, true, existing.remove(id.as_str()), limits))
            .collect::<Result<Vec<_>>>()?;
        rows.extend(retained);
        provider.insert("apiKey".into(), json!(KEY));
        provider.insert("baseUrl".into(), json!(list.url));
        provider.insert("model".into(), json!(selected));
        provider.insert("models".into(), Value::Array(rows));
        if current.is_none_or(|p| limits.generated(&catalog_digest(p))) {
            limits.remember(&catalog_digest(&root["providers"]["crabforge"]));
        }
    } else {
        if current.is_some_and(|p| limits.generated(&catalog_digest(p))) {
            section(root, "providers")?.remove("crabforge");
            if root["providers"].as_object().is_some_and(|p| p.is_empty()) {
                root.remove("providers");
            }
        }
        for id in list.models {
            legacy.push(row(list, id, false, existing.remove(id.as_str()), limits)?);
        }
    }
    if !modern || had_legacy {
        let providers = section(root, "modelProviders")?;
        if legacy.is_empty() {
            providers.remove("openai");
            if providers.is_empty() {
                root.remove("modelProviders");
            }
        } else {
            providers.insert("openai".into(), Value::Array(legacy));
        }
    }
    let model = section(root, "model")?;
    if modern {
        model.insert("name".into(), json!(format!("crabforge/{selected}")));
        model.remove("baseUrl");
    } else {
        model.insert("name".into(), json!(selected));
        model.insert("baseUrl".into(), json!(list.url));
    }
    section(section(root, "security")?, "auth")?.insert("selectedType".into(), json!("openai"));
    share(
        root,
        limits,
        list.config
            .agent_compact_pct
            .get("qwen")
            .copied()
            .filter(|_| !modern),
    )?;
    jsonc::sync_document(source, &initial, &next)
}
