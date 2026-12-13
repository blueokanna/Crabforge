//! Synchronize saved model lists. Native files are written only by the
//! separate profile apply operation, after validating the current catalog.
use super::*;
use crate::backup_sync::{Transfer, named};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};

fn check(library: &Library) -> Result<()> {
    for (name, profile) in library {
        validate_name(name)?;
        ensure!(!profile.is_empty(), "empty client profile");
        for (client, models) in profile {
            Client::parse(client)?;
            let mut seen = HashSet::new();
            ensure!(
                !models.is_empty()
                    && models.iter().all(|id| {
                        seen.insert(id)
                            && (config::valid_model_ref(id)
                                || id
                                    .strip_prefix("group/")
                                    .is_some_and(config::valid_group_name))
                    }),
                "invalid client model list"
            );
        }
    }
    Ok(())
}

// Magpie stores profile fields, library assignments and model lists together.
// Only explicit selections have a lossless representation in our picker.
fn selections(profiles: &Map, local: &Library) -> Result<Library> {
    let mut library = Library::new();
    let mut remaining_bytes = config::MAX_CONFIG;
    for (name, profile) in profiles.iter() {
        ensure!(profile.is_object(), "invalid remote profile");
        let Some(models) = profile.get("models").filter(|v| !v.is_null()) else {
            continue;
        };
        for (client, list) in models
            .as_object()
            .context("invalid remote model lists")?
            .iter()
        {
            if Client::parse(client).is_err() {
                continue;
            }
            let fields = list
                .as_object()
                .context("invalid remote client model list")?;
            let strings = |key| -> Result<&[Value]> {
                match fields.get(key) {
                    None | Some(Value::Null) => Ok(&[]),
                    Some(Value::Array(ids)) if ids.iter().all(Value::is_string) => Ok(ids),
                    _ => anyhow::bail!("invalid remote model list"),
                }
            };
            if fields.get("only").and_then(Value::as_bool) != Some(true)
                || fields
                    .keys()
                    .any(|key| !matches!(key, "only" | "picked" | "order"))
                || strings("picked")?.is_empty()
            {
                // A formerly compatible list can become a visibility filter.
                // Its absence from our projection must never mean deletion.
                ensure!(
                    !local
                        .get(name)
                        .is_some_and(|clients| clients.contains_key(client)),
                    "profile {name} has incompatible remote selections for {client}"
                );
                continue;
            }
            validate_name(name)?;
            let picked = strings("picked")?;
            let name_bytes = if library.contains_key(name) {
                0
            } else {
                name.len()
            };
            let size = picked
                .iter()
                .filter_map(Value::as_str)
                .map(|s| s.len() + 2)
                .sum::<usize>();
            remaining_bytes = remaining_bytes
                .checked_sub(name_bytes + client.len() + size)
                .context("remote client profiles exceed 1 MiB")?;
            let order = strings("order")?;
            let mut remaining: HashSet<_> = picked.iter().filter_map(Value::as_str).collect();
            ensure!(
                remaining.len() == picked.len(),
                "duplicate remote model selection"
            );
            let selected = order
                .iter()
                .chain(picked)
                .filter_map(Value::as_str)
                .filter(|id| remaining.remove(*id))
                .map(str::to_owned)
                .collect();
            library
                .entry(name.to_owned())
                .or_default()
                .insert(client.to_owned(), selected);
        }
    }
    check(&library)?;
    ensure!(
        crate::json::encoded_len(&library).map_err(anyhow::Error::msg)? <= config::MAX_CONFIG,
        "remote client profiles exceed 1 MiB"
    );
    Ok(library)
}

fn update(profiles: &mut Map, remote: &Library, merged: &Library) -> Result<()> {
    let empty = Profile::new();
    for name in named::changed(remote, merged) {
        let mut profile = match profiles.remove(name) {
            Some(Value::Object(fields)) => fields,
            None => Map::new(),
            _ => anyhow::bail!("invalid remote profile"),
        };
        let mut lists = match profile.remove("models") {
            Some(Value::Object(fields)) => fields,
            None | Some(Value::Null) => Map::new(),
            _ => anyhow::bail!("invalid remote model lists"),
        };
        let before = remote.get(name).unwrap_or(&empty);
        let after = merged.get(name).unwrap_or(&empty);
        for client in named::changed(before, after) {
            if let Some(ids) = after.get(client) {
                lists.insert(
                    client.clone(),
                    json!({"only":true,"picked":ids,"order":ids}),
                );
            } else {
                lists.remove(client);
            }
        }
        if !lists.is_empty() {
            profile.insert("models".into(), Value::Object(lists));
        }
        if !profile.is_empty() {
            profiles.insert(name.clone(), Value::Object(profile));
        }
    }
    Ok(())
}

fn changes(previous: &Library, next: &Library) -> Vec<Value> {
    let rows = |profile: Option<&Profile>| {
        profile.map(|clients| {
            clients
                .iter()
                .flat_map(|(client, models)| {
                    models
                        .iter()
                        .enumerate()
                        .map(move |(i, model)| format!("{client} · {} · {model}", i + 1))
                })
                .collect::<Vec<_>>()
        })
    };
    named::changed(previous, next)
        .into_iter()
        .map(|name| {
            json!({
                "name":name, "before":rows(previous.get(name)), "after":rows(next.get(name))
            })
        })
        .collect()
}

pub(crate) fn sync(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let document = transfer.store.read()?;
    transfer.check()?;
    let (format, mut bundle) = match &document {
        Some(doc) => config::decode_backup(&doc.content, transfer.passphrase)?,
        None => {
            let prefix = if transfer.store.legacy() {
                config::LEGACY_FORMAT_PREFIX
            } else {
                "crabforge"
            };
            (
                format!("{prefix}-backup"),
                BTreeMap::from([("version".into(), json!(2))]),
            )
        }
    };
    let path = native_settings::path(&root.join("client-profiles.json"))?;
    let comparison =
        native_settings::path(&root.join(format!("profile-sync-{}.json", transfer.identity)))?;
    let (local, original, base) = {
        let _lock = native_settings::lock_while(root, transfer.active)?;
        let (local, original) = load(root)?;
        let base = named::baseline(&comparison, config::MAX_CONFIG)?;
        ensure!(
            original.is_some() || base.is_empty(),
            "local profile library disappeared"
        );
        (local, original, base)
    };
    check(&local)?;
    let mut profiles = match bundle.remove("profiles") {
        Some(Value::Object(map)) => map,
        None | Some(Value::Null) if base.is_empty() => Map::new(),
        _ => anyhow::bail!("missing or invalid remote profiles section"),
    };
    let remote = selections(&profiles, &local)?;
    let merged = named::merge(&local, &remote, &base, "client profile")?;
    let text = encode(&merged)?;
    ensure!(
        text.len() <= config::MAX_CONFIG,
        "client profiles exceed 1 MiB"
    );
    let next = named::fingerprint(&merged)?;
    let state = nextjson::to_string(&next).map_err(anyhow::Error::msg)?;
    ensure!(
        state.len() <= config::MAX_CONFIG,
        "profile sync baseline exceeds 1 MiB"
    );
    let mut digest = Sha256::new()
        .chain_update(b"crabforge/profiles/v1\0")
        .chain_update(&transfer.identity)
        .chain_update(encode(&local)?)
        .chain_update(&text)
        .chain_update(nextjson::to_vec(&base).map_err(anyhow::Error::msg)?);
    if let Some(doc) = &document {
        digest.update(Sha256::digest(&doc.content));
        digest.update(doc.version.as_deref().unwrap_or_default());
    }
    let revision = transfer.reviewed_revision(hex::encode(digest.finalize()));
    ensure!(
        transfer.revision.is_none_or(|v| v == revision),
        "client profiles changed, preview the sync again"
    );
    update(&mut profiles, &remote, &merged)?;
    let report = json!({"revision":revision,"applied":transfer.applying(),
        "upload":named::changed(&remote,&merged),"download":named::changed(&local,&merged),
        "localChanges":changes(&local,&merged),"remoteChanges":changes(&remote,&merged)});
    if !transfer.applying() {
        return Ok(report);
    }
    if remote != merged {
        bundle.insert("profiles".into(), Value::Object(profiles));
        let bytes = config::encode_backup(&bundle, transfer.passphrase, format)?;
        transfer.write(document.as_ref(), &bytes)?;
    }
    let _lock = native_settings::lock_while(root, transfer.active)?;
    ensure!(
        native_settings::read(&path)? == original
            && named::baseline(&comparison, config::MAX_CONFIG)? == base,
        "local client profiles changed during sync"
    );
    let mut edits = Vec::new();
    if local != merged {
        edits.push(Edit {
            file: path,
            before: original,
            updated: text,
        });
    }
    if next != base {
        edits.push(Edit {
            before: native_settings::read(&comparison)?,
            file: comparison,
            updated: state,
        });
    }
    transfer.check()?;
    commit(&edits)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_list_roundtrip_preserves_unrelated_magpie_fields_and_order() -> Result<()> {
        let mut bundle = json!({"Portable":{
            "library":{"instructions":["private"]}, "codex.model":"existing",
            "models":{
                "codex":{"only":true,"picked":["p/chat","group/work","auto/test"],"order":["absent/model","group/work","p/chat"]},
                "claude":{"visible":["private"]},"other":{"only":true,"picked":["outside"]}
            }}, "unrelated":{"claude.login":"private"}});
        let profiles = bundle.as_object_mut().unwrap();
        let remote = selections(profiles, &Library::new())?;
        assert_eq!(
            remote["Portable"]["codex"],
            ["group/work", "p/chat", "auto/test"]
        );
        assert_eq!(remote.len(), 1);
        assert_eq!(remote["Portable"].len(), 1);
        assert!(!encode(&remote)?.contains("private"));
        let mut merged = remote.clone();
        let clients = merged.get_mut("Portable").unwrap();
        clients.get_mut("codex").unwrap().swap(0, 1);
        clients.insert("antigravity".into(), vec!["p/fast".into()]);
        update(profiles, &remote, &merged)?;
        assert_eq!(selections(profiles, &merged)?, merged);
        assert_eq!(
            profiles.get("Portable").unwrap()["models"]["codex"]["order"],
            json!(["p/chat", "group/work", "auto/test"])
        );
        update(profiles, &merged, &Library::new())?;
        assert!(crate::json::equivalent(
            &bundle,
            &json!({"Portable":{
            "library":{"instructions":["private"]},"codex.model":"existing",
            "models":{"claude":{"visible":["private"]},"other":{"only":true,"picked":["outside"]}}},
            "unrelated":{"claude.login":"private"}})
        ));
        Ok(())
    }

    #[test]
    fn incompatible_profile_cannot_erase_a_previously_synced_list() {
        let local = Library::from([(
            "work".into(),
            Profile::from([("codex".into(), vec!["p/a".into()])]),
        )]);
        for list in [
            json!({"hidden":["p/a"]}),
            json!({"only":true,"picked":[]}),
            json!({"only":true,"picked":["p/a","p/a"]}),
            json!({"only":true,"picked":["../../settings.json"]}),
            json!({"only":true,"picked":["p/a"],"order":[1]}),
        ] {
            let profiles = json!({"work":{"models":{"codex":list}}});
            assert!(selections(profiles.as_object().unwrap(), &local).is_err());
        }
    }
}
