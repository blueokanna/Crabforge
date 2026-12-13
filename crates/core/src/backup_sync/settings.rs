//! Three-way merge of portable preferences inside the encrypted settings object.
//! Only the approved keys take part, even if the local settings API grows.
use super::{Transfer, named};
use crate::{
    config::{self, Config},
    preferences,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

type Values = BTreeMap<String, Value>;
const KEYS: &[&str] = &[
    "groupFirstToken",
    "groupPatience",
    "classifyTimeout",
    "vision",
    "imageGen",
    "videoGen",
    "searcher",
    "searcherThen",
    "searchFirst",
    "searchCount",
    "searchApiPlan",
];

fn keys(legacy: bool) -> impl Iterator<Item = &'static str> {
    // The Magpie search API plan lives in the separate searches section.
    KEYS.iter()
        .copied()
        .filter(move |k| !legacy || *k != "searchApiPlan")
}

// Absence in the comparison means the local default. This lets a new device
// accept non-defaults and makes subsequent resets real, mergeable changes.
fn projection(cfg: &Config, legacy: bool) -> Result<Values> {
    let defaults = Config::default();
    let mut values = Values::new();
    for key in keys(legacy) {
        let read = preferences::field(key)?.read;
        let value = read(cfg);
        if matches!(key, "vision" | "imageGen" | "videoGen" | "searcher")
            && value.as_str() == Some("auto")
        {
            continue;
        }
        if legacy && key == "groupFirstToken" && cfg.default_group_first_content == -1 {
            // Both -1 and 0 mean unlimited at the root. Magpie accepts 0.
            continue;
        }
        if value != read(&defaults) {
            values.insert(key.into(), value);
        }
    }
    Ok(values)
}

fn decode(map: &Map, legacy: bool) -> Result<Values> {
    let mut cfg = Config::default();
    // Omitted patience means a sixty-second wait in a Magpie settings object.
    if legacy {
        cfg.default_group_patience = 0;
    }
    for key in keys(legacy) {
        let Some(value) = map.get(key) else { continue };
        match key {
            "searchFirst" if matches!(value.as_str(), Some("" | "model")) => continue,
            "searchCount" if crate::json::unsigned(value) == Some(0) => continue,
            "searcherThen" => ensure!(
                value.as_array().is_some_and(|v| v.len() <= 8
                    && v.iter()
                        .all(|id| id.as_str().is_some_and(|s| s.len() <= 512))),
                "invalid remote search alternatives"
            ),
            _ => ensure!(
                value.as_number().is_some() || value.as_str().is_some_and(|s| s.len() <= 512),
                "invalid remote setting {key}"
            ),
        }
        let write = preferences::field(key)?
            .write
            .context("unavailable preference")?;
        write(&mut cfg, value).map_err(|_| anyhow::anyhow!("invalid remote setting {key}"))?;
    }
    cfg.validate()?;
    projection(&cfg, legacy)
}

fn update(map: &mut Map, remote: &Values, merged: &Values, legacy: bool) -> Result<()> {
    for key in named::changed(remote, merged) {
        if let Some(value) = merged.get(key) {
            ensure!(
                !(legacy && key == "videoGen" && value.as_str() == Some("off")),
                "Magpie backups do not support disabling video generation independently"
            );
            map.insert(key.clone(), value.clone());
        } else {
            map.remove(key);
        }
    }
    if legacy && !merged.contains_key("groupPatience") {
        map.insert("groupPatience".into(), json!(-1));
    }
    Ok(())
}

fn changes(from: &Values, to: &Values) -> Vec<Value> {
    let rows = |value: Option<&Value>| {
        value.map(|v| match v {
            Value::Array(ids) => ids
                .iter()
                .enumerate()
                .map(|(i, id)| format!("{} · {}", i + 1, id.as_str().unwrap_or_default()))
                .collect(),
            Value::String(s) => vec![s.clone()],
            _ => vec![v.to_string()],
        })
    };
    named::changed(from, to)
        .into_iter()
        .map(|key| json!({"name":key, "before": rows(from.get(key)), "after":rows(to.get(key))}))
        .collect()
}

pub(super) fn sync(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let legacy = bundle.format == format!("{}-backup", config::LEGACY_FORMAT_PREFIX);
    let path = root.join(format!("settings-sync-{}.json", transfer.identity));
    let settings = root.join("settings.json");
    let (cfg, base) = {
        let _lock = config::settings_lock_while(root, transfer.active)?;
        let base = named::baseline(&path, config::MAX_CONFIG)?;
        ensure!(
            base.is_empty() || settings.try_exists()?,
            "local settings disappeared"
        );
        (config::load(root)?, base)
    };
    let (mut map, remote) = match bundle.sections.remove("settings") {
        Some(Value::Object(map)) => {
            let values = decode(&map, legacy)?;
            (map, values)
        }
        None | Some(Value::Null) if base.is_empty() => (Map::new(), Values::new()),
        _ => anyhow::bail!("missing or invalid remote settings section"),
    };
    let local = projection(&cfg, legacy)?;
    let merged = named::merge(&local, &remote, &base, "setting")?;
    let original = cfg.to_json()?;
    let download = named::changed(&local, &merged);
    let next = if download.is_empty() {
        None
    } else {
        let edits = download
            .iter()
            .map(|key| (key.as_str(), merged.get(*key).unwrap_or(&Value::Null)));
        let cfg = preferences::edit(cfg, edits)?;
        Some(config::settings_bytes(&cfg)?)
    };
    update(&mut map, &remote, &merged, legacy)?;
    let baseline = named::fingerprint(&merged)?;
    let digest = Sha256::new()
        .chain_update(b"crabforge/settings/v1\0")
        .chain_update(&transfer.identity)
        .chain_update(&original)
        .chain_update(nextjson::to_vec(&base).map_err(anyhow::Error::msg)?)
        .chain_update(nextjson::to_vec(&baseline).map_err(anyhow::Error::msg)?);
    let revision = bundle.revision(transfer, digest);
    ensure!(
        transfer.revision.is_none_or(|r| r == revision),
        "settings changed, preview the sync again"
    );
    let report = json!({"revision":revision,"applied":transfer.applying(),
        "upload":named::changed(&remote,&merged),"download":download,
        "localChanges":changes(&local,&merged),"remoteChanges":changes(&remote,&merged)});
    if !transfer.applying() {
        return Ok(report);
    }
    if remote != merged {
        bundle.upload(transfer, "settings", Value::Object(map))?;
    }
    let _lock = config::settings_lock_while(root, transfer.active)?;
    ensure!(
        config::load(root)?.to_json()? == original
            && named::baseline(&path, config::MAX_CONFIG)? == base,
        "local settings changed during sync"
    );
    transfer.check()?;
    if let Some(bytes) = next {
        config::replace_contents(&settings, &bytes, None)?;
    }
    if baseline != base {
        let state = nextjson::to_vec(&baseline).map_err(anyhow::Error::msg)?;
        config::replace_contents(&path, &state, None)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magpie_defaults_and_unmanaged_preferences_round_trip() -> Result<()> {
        let mut value = json!({"searchFirst":"model","searchCount":0,"vision":"auto",
            "searchApiPlan":"unknown","lan":true,"proxy":"@office","port":4567,
            "searcherThen":["lab/b","lab/a"],"other":{"enabled":true}});
        let map = value.as_object_mut().unwrap();
        let remote = decode(map, true)?;
        assert_eq!(
            json!(remote),
            json!({"groupPatience":0,"searcherThen":["lab/b","lab/a"]})
        );
        let cfg = Config {
            default_group_first_content: -1,
            search_api_plan: "tavily".into(),
            search_first: config::SearchFirst::Api,
            searcher_then: vec!["lab/a".into(), "lab/b".into()],
            ..Default::default()
        };
        let desired = projection(&cfg, true)?;
        update(map, &remote, &desired, true)?;
        assert_eq!(decode(map, true)?, desired);
        assert!(crate::json::equivalent(
            &value,
            &json!({"searchFirst":"api","searchCount":0,"vision":"auto",
            "searchApiPlan":"unknown","lan":true,"proxy":"@office","port":4567,"groupPatience":-1,
            "searcherThen":["lab/a","lab/b"],"other":{"enabled":true}})
        ));
        Ok(())
    }

    #[test]
    fn malformed_and_unavailable_settings_cannot_authorize_a_partial_edit() -> Result<()> {
        for value in [
            json!({"searchCount":21}),
            json!({"classifyTimeout":true}),
            json!({"groupPatience":241}),
            json!({"searcherThen":["lab/a","lab/a"]}),
            json!({"searchFirst":"unknown"}),
            json!({"vision":null}),
        ] {
            assert!(
                decode(value.as_object().unwrap(), false).is_err(),
                "{value}"
            );
        }
        let cfg = Config::parse(
            r#"{"providers":[{"id":"lab","models":["chat"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
        )?;
        for (key, value) in [
            ("imageGen", json!("lab/chat")),
            ("videoGen", json!("lab/chat")),
            ("vision", json!("missing/model")),
            ("searcherThen", json!(["missing"])),
        ] {
            assert!(
                preferences::edit(cfg.clone(), [("groupFirstToken", &json!(9)), (key, &value)])
                    .is_err()
            );
        }
        Ok(())
    }
}
