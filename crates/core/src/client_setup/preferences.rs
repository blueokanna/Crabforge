//! Magpie's agentFiles section. Only existing native documents participate.
//! Keep local paths, unrecognized rows, and the rest of each document intact.
use super::{Edit, config, jsonc, native_settings, profiles, toml_config};
use crate::{
    agents::NativeAgent,
    backup_sync::{Transfer, named},
    local_secret,
};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

mod fields;
#[cfg(test)]
mod tests;

const AGENTS: [NativeAgent; 3] = [NativeAgent::Claude, NativeAgent::Codex, NativeAgent::Pi];
const SECTION: &str = "agentFiles";

fn target(agent: NativeAgent) -> Result<PathBuf> {
    let dir = agent.home().context("missing client home")?;
    ensure!(dir.is_absolute(), "expected an absolute client home");
    native_settings::path(&dir.join(if agent == NativeAgent::Codex {
        "config.toml"
    } else {
        "settings.json"
    }))
}

fn decode(agent: &str, source: &str) -> Result<Value> {
    if agent == "codex" {
        return toml_config::parse(source).map(Value::Object);
    }
    if source.trim_start_matches('\u{feff}').trim().is_empty() {
        return Ok(json!({}));
    }
    jsonc::unique_document(source)
}

fn render(agent: &str, source: &str, old: &Value, new: &Value) -> Result<String> {
    let text = if agent == "codex" {
        toml_config::render(source, new.as_object().context("invalid client table")?)?
    } else {
        let raw = if source.trim_start_matches('\u{feff}').trim().is_empty() {
            format!("{source}{{}}")
        } else {
            source.to_owned()
        };
        let text = jsonc::sync_document(&raw, old, new)?;
        ensure!(
            decode(agent, &text)? == *new,
            "client document changed during editing"
        );
        text
    };
    ensure!(
        text.len() <= config::MAX_CONFIG,
        "client settings exceed 1 MiB"
    );
    Ok(text)
}

fn put(doc: &mut Value, path: &str, value: Value) -> Result<()> {
    let mut map = doc.as_object_mut().context("invalid settings")?;
    let mut parts = path.split('.').peekable();
    while let Some(key) = parts.next() {
        if parts.peek().is_none() {
            map.insert(key.to_owned(), value);
            break;
        }
        if !map.contains_key(key) {
            map.insert(key.to_owned(), Value::Object(Map::new()));
        }
        map = map
            .get_mut(key)
            .and_then(Value::as_object_mut)
            .context("invalid client settings object")?;
    }
    Ok(())
}

fn lookup<'a>(doc: &'a Value, path: &str) -> Result<Option<&'a Value>> {
    let mut value = doc;
    for key in path.split('.') {
        let Some(child) = value
            .as_object()
            .context("invalid client settings object")?
            .get(key)
        else {
            return Ok(None);
        };
        value = child;
    }
    Ok(Some(value))
}

// Preserve foreign agent IDs and fields. Reject ambiguous paths before
// projecting leaves: a parent and one of its children cannot both be leaves.
fn keys(row: &Value) -> Result<BTreeMap<String, usize>> {
    let mut index = BTreeMap::new();
    if let Some(keys) = row.get("keys").filter(|v| !v.is_null()) {
        let keys = keys.as_array().context("invalid client settings list")?;
        ensure!(keys.len() <= 4096, "too many client preferences");
        let mut parents = BTreeSet::new();
        for (i, key) in keys.iter().enumerate() {
            let parts = key
                .get("path")
                .and_then(Value::as_array)
                .context("invalid client setting path")?;
            ensure!(
                !parts.is_empty() && parts.len() <= 16,
                "invalid client setting depth"
            );
            let mut path = String::new();
            for part in parts {
                let part = part.as_str().context("invalid client setting key")?;
                ensure!(
                    !part.is_empty() && part.len() <= 128 && !part.contains('.'),
                    "ambiguous client setting path"
                );
                if !path.is_empty() {
                    ensure!(!index.contains_key(&path), "overlapping client settings");
                    parents.insert(path.clone());
                    path.push('.');
                }
                path.push_str(part);
            }
            ensure!(
                !parents.contains(&path) && index.insert(path, i).is_none(),
                "duplicate or overlapping client settings"
            );
        }
    }
    Ok(index)
}

#[derive(Default)]
struct Plan {
    edits: Vec<Edit>,
    owners: Vec<&'static str>,
    upload: Vec<String>,
    download: Vec<String>,
    remote_changes: Vec<Value>,
    local_changes: Vec<Value>,
    skipped: BTreeSet<String>,
    digest: Sha256,
}

fn change(name: &str, before: Option<&Value>, after: &Value) -> Value {
    json!({"name":name, "before":fields::label(before), "after":fields::label(Some(after))})
}

fn hash(value: &Value) -> String {
    hex::encode(Sha256::digest(value.to_string()))
}

fn choose(
    local: Option<&Value>,
    remote: Option<&Value>,
    previous: Option<&String>,
    merge: bool,
) -> Result<(Value, Value)> {
    let selected = match (local, remote) {
        (Some(a), Some(b)) if a == b => a,
        (Some(a), Some(b)) if merge => return Ok((fields::union(a, b), fields::union(b, a))),
        (Some(a), Some(b)) => match previous {
            None => b,
            Some(base) if *base == hash(a) => b,
            Some(base) if *base == hash(b) => a,
            _ => bail!("both copies changed"),
        },
        (Some(v), None) | (None, Some(v)) => v,
        _ => bail!("missing client setting"),
    };
    Ok((selected.clone(), selected.clone()))
}

fn stage(
    root: &Path,
    transfer: &Transfer<'_>,
    files: &mut Vec<Value>,
    home: &Path,
    targets: &[(NativeAgent, PathBuf)],
) -> Result<Plan> {
    let scheduled = transfer.active.is_some() && transfer.revision.is_none();
    let mut plan = Plan::default();
    plan.digest.update(b"crabforge/client-settings/v1\0");
    plan.digest.update(&transfer.identity);
    plan.digest
        .update(Sha256::digest(home.as_os_str().as_encoded_bytes()));
    let path =
        native_settings::path(&root.join(format!("agent-files-{}.json", transfer.identity)))?;
    let original = native_settings::read(&path)?;
    let mut base = named::baseline(&path, config::MAX_CONFIG)?;
    let previous = base.clone();
    plan.digest
        .update(Sha256::digest(original.as_deref().unwrap_or_default()));
    let mut paths = BTreeSet::from([
        path.clone(),
        native_settings::path(&root.join("settings.json"))?,
    ]);
    for (agent, file) in targets {
        transfer.check()?;
        let id = agent.id();
        let profile = hex::encode(Sha256::digest(file.as_os_str().as_encoded_bytes()));
        plan.digest.update(&profile);
        ensure!(
            paths.insert(file.clone()),
            "a client settings file overlaps another configuration"
        );
        let mut rows = files
            .iter_mut()
            .filter(|r| r.get("agent").and_then(Value::as_str) == Some(id));
        let row = rows.next();
        ensure!(rows.next().is_none(), "duplicate {id} settings");
        let source = match native_settings::read(file) {
            Ok(Some(source)) => source,
            Ok(None) if row.is_none() => continue,
            _ => {
                plan.skipped.insert(id.into());
                continue;
            }
        };
        plan.digest.update(Sha256::digest(&source));
        let Ok(document) = decode(id, &source) else {
            plan.skipped.insert(id.into());
            continue;
        };
        let mut new_row = json!({"agent":id});
        let exists = row.is_some();
        let row = row.unwrap_or(&mut new_row);
        if row
            .get("unread")
            .is_some_and(|v| v.as_bool() != Some(false))
        {
            plan.skipped.insert(id.into());
            continue;
        }
        let index = keys(row)?;
        let mut next = document.clone();
        let uploads = plan.upload.len();
        let scoped = format!("{id}.{profile}.");
        for &(key, kind) in fields::fields(id) {
            let name = format!("{id}.{key}");
            let baseline = format!("{scoped}{key}");
            let old = base.get(&baseline);
            let merge = kind.union(id);
            let entry = index.get(key).map(|i| &row["keys"][*i]);
            let Ok(local) = lookup(&document, key) else {
                plan.skipped.insert(name);
                continue;
            };
            if local.is_none() && entry.is_none() {
                continue;
            }
            let valid = |v: &Value, remote| {
                kind.portable(v, home, remote)
                    .context("unsupported preference")
            };
            let a = local.map(|v| valid(v, false)).transpose();
            let b = entry
                .map(|e| {
                    ensure!(
                        e.as_object().is_some_and(|o| o
                            .keys()
                            .all(|k| matches!(k, "path" | "value" | "merge")))
                            && e.get("merge").is_none_or(|v| v.as_bool() == Some(merge)),
                        "unsupported preference fields"
                    );
                    valid(e.get("value").context("missing preference")?, true)
                })
                .transpose();
            let (Ok(a), Ok(b)) = (a, b) else {
                plan.skipped.insert(name);
                continue;
            };
            // A removed preference never authorizes restoring it or removing
            // its peer. New keys and access changes need a reviewed apply.
            if (old.is_some() && (a.is_none() || b.is_none()))
                || scheduled && (old.is_none() || (!kind.automatic() && a != b))
            {
                plan.skipped.insert(name);
                continue;
            }
            let (left, right) = choose(a.as_ref(), b.as_ref(), old, merge)
                .with_context(|| format!("conflicting client setting {name}"))?;
            ensure!(
                kind.portable(&left, home, true).is_some(),
                "too many entries in {name}"
            );
            if a.as_ref() != Some(&left) {
                put(
                    &mut next,
                    key,
                    kind.native(&left, home)
                        .context("invalid local preference")?,
                )?;
                plan.local_changes.push(change(&name, a.as_ref(), &left));
                plan.download.push(name.clone());
            }
            if b.as_ref() != Some(&right) {
                let mut update = json!({"path":key.split('.').collect::<Vec<_>>(), "value":right});
                if merge {
                    update
                        .as_object_mut()
                        .unwrap()
                        .insert("merge".into(), json!(true));
                }
                if row.get("keys").is_none_or(Value::is_null) {
                    row.as_object_mut()
                        .unwrap()
                        .insert("keys".into(), json!([]));
                }
                let list = row.get_mut("keys").unwrap().as_array_mut().unwrap();
                if let Some(i) = index.get(key) {
                    list[*i] = update;
                } else {
                    list.push(update);
                }
                plan.remote_changes.push(change(&name, b.as_ref(), &right));
                plan.upload.push(name);
            }
            base.insert(baseline, hash(&left));
        }
        if uploads != plan.upload.len() {
            keys(row)?;
            if !exists {
                files.push(new_row);
            }
        }
        if next != document {
            let updated = render(id, &source, &document, &next)
                .map_err(|_| anyhow::anyhow!("cannot safely edit {id} settings"))?;
            plan.edits.push(Edit {
                file: file.clone(),
                before: Some(source),
                updated,
            });
            plan.owners.push(id);
        }
    }
    if base != previous {
        let updated = nextjson::to_string(&base).map_err(anyhow::Error::msg)?;
        ensure!(
            updated.len() <= config::MAX_CONFIG,
            "client settings history exceeds 1 MiB"
        );
        plan.edits.push(Edit {
            file: path,
            before: original,
            updated,
        });
    }
    for edit in &plan.edits {
        plan.digest.update(Sha256::digest(&edit.updated));
    }
    plan.digest.update(Sha256::digest(
        json!([plan.upload, plan.download, plan.skipped]).to_string(),
    ));
    Ok(plan)
}

fn protection(agent: &str, path: &Path, after: &str) -> String {
    let digest = Sha256::new()
        .chain_update(path.as_os_str().as_encoded_bytes())
        .chain_update(Sha256::digest(after))
        .finalize();
    format!("client-settings/v1/{agent}/{}", hex::encode(digest))
}

// Keep the last successful recovery copy until the native writes and the
// baseline have all committed. If the process exits between these steps,
// only a pending copy bound to the actual post-write file can be promoted.
fn recovery(dir: &Path, id: &str, file: &Path, current: &str) -> Result<(PathBuf, PathBuf)> {
    let saved = dir.join(format!("{id}.bin"));
    let pending = dir.join(format!("{id}.pending"));
    match config::read_limited(&pending, config::MAX_CONFIG + 4096) {
        Ok(data) => {
            let root = dir.parent().context("missing data directory")?;
            if local_secret::transform(root, &protection(id, file, current), &data, false).is_ok() {
                fs::rename(&pending, &saved)?;
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
    }
    Ok((pending, saved))
}

fn commit(root: &Path, transfer: &Transfer<'_>, plan: &Plan) -> Result<()> {
    let mut copies = Vec::new();
    for (id, edit) in plan.owners.iter().zip(&plan.edits) {
        transfer.check()?;
        let dir = config::private_subdirectories(root, &["client-settings"])?;
        let source = edit.before.as_deref().context("missing client settings")?;
        let (pending, saved) = recovery(&dir, id, &edit.file, source)?;
        let key = protection(id, &edit.file, &edit.updated);
        let data = local_secret::transform(root, &key, source.as_bytes(), true)?;
        config::replace_contents(&pending, &data, None)?;
        copies.push((pending, saved));
    }
    transfer.check()?;
    profiles::commit(&plan.edits)?;
    for (pending, saved) in copies {
        fs::rename(pending, saved)?;
    }
    Ok(())
}

/// Restore only when both the profile and every byte still match the last sync.
pub fn undo(root: &Path, agent: &str) -> Result<()> {
    let owner = AGENTS
        .into_iter()
        .find(|a| a.id() == agent)
        .context("unsupported client")?;
    let _lock = native_settings::lock(root)?;
    let path = target(owner)?;
    let current = native_settings::read(&path)?.context("missing client settings")?;
    let dir = config::private_subdirectories(root, &["client-settings"])?;
    let (_, saved) = recovery(&dir, agent, &path, &current)?;
    let sealed = config::read_limited(&saved, config::MAX_CONFIG + 4096)?;
    let data = local_secret::transform(root, &protection(agent, &path, &current), &sealed, false)
        .context("client settings changed or recovery copy is unavailable")?;
    native_settings::write(&path, Some(&current), Some(std::str::from_utf8(&data)?))?;
    fs::remove_file(saved)?;
    Ok(())
}

pub(crate) fn sync(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let home = std::env::home_dir().context("missing home directory")?;
    merge(root, transfer, &home, || {
        AGENTS.into_iter().map(|a| Ok((a, target(a)?))).collect()
    })
}

pub(crate) fn merge(
    root: &Path,
    transfer: &Transfer<'_>,
    home: &Path,
    targets: impl Fn() -> Result<Vec<(NativeAgent, PathBuf)>>,
) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let files = match bundle.sections.remove(SECTION) {
        Some(Value::Array(rows)) => rows,
        None | Some(Value::Null) => Vec::new(),
        _ => bail!("invalid agentFiles section"),
    };
    ensure!(
        files.len() <= 256
            && crate::json::encoded_len(&files).map_err(anyhow::Error::msg)?
                <= 4 * config::MAX_CONFIG,
        "remote client settings exceed their limit"
    );
    let mut changes = files.clone();
    let lock = || native_settings::lock_while(root, transfer.active);
    let plan = {
        let _guard = lock()?;
        stage(root, transfer, &mut changes, home, &targets()?)?
    };
    let revision = bundle.revision(transfer, plan.digest.clone());
    ensure!(
        transfer.revision.is_none_or(|r| r == revision),
        "client settings changed, preview the sync again"
    );
    let report = json!({"revision":revision,"applied":transfer.applying(),"upload":plan.upload,"download":plan.download,
        "localChanges":plan.local_changes,"remoteChanges":plan.remote_changes,"skipped":plan.skipped});
    if !plan.upload.is_empty() {
        ensure!(
            changes.len() <= 256
                && crate::json::encoded_len(&changes).map_err(anyhow::Error::msg)?
                    <= 4 * config::MAX_CONFIG,
            "merged client settings exceed their limit"
        );
    }
    if !transfer.applying() {
        return Ok(report);
    }
    drop(plan.edits);
    if !plan.upload.is_empty() {
        bundle.upload(transfer, SECTION, Value::Array(changes))?;
    }
    let _guard = lock()?;
    let mut files = files;
    let current = stage(root, transfer, &mut files, home, &targets()?)?;
    ensure!(
        current.digest.clone().finalize() == plan.digest.finalize(),
        "local client settings changed during sync"
    );
    commit(root, transfer, &current)?;
    Ok(report)
}
