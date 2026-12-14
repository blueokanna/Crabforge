//! A model and its reasoning level move together. Native menus, account
//! state, custom endpoints and arbitrary client fields stay on this device.
use super::*;
use crate::backup_sync::{Transfer, named};
use nextjson::NsonSerialize;
use std::collections::{BTreeSet, HashSet};

#[derive(Clone, PartialEq, Eq, NsonSerialize)]
struct Pick {
    model: String,
    effort: String,
}

type Picks = BTreeMap<String, Pick>;
const SUBAGENT: &str = "agy.subagent";

fn clients() -> impl Iterator<Item = Client> {
    crate::agents::CLIENTS
        .iter()
        .filter_map(|(id, _)| Client::parse(id).ok())
        .filter(|c| *c != Client::Dsh)
}

fn prefix(client: Client, legacy: bool) -> &'static str {
    if !legacy || matches!(client, Client::Codex | Client::Claude) {
        ""
    } else {
        "magpie/"
    }
}

// Only read the specific keys we can publish. In particular a different
// platform, a WSL profile and a provider selection must survive a write.
fn fields(map: &Map) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for client in clients() {
        for field in ["model", "effort"] {
            if field == "effort" && !effort_field(client) {
                continue;
            }
            let key = format!("{}.{field}", client.id());
            if let Some(value) = map.get(&key) {
                let text = value
                    .as_str()
                    .filter(|v| v.len() <= config::MAX_CONFIG)
                    .context("invalid remote client selection")?;
                out.insert(key, text.to_owned());
            }
        }
    }
    Ok(out)
}

fn changes(before: &Picks, after: &Picks) -> Vec<Value> {
    let label = |pick: Option<&Pick>| {
        pick.map(|p| {
            if p.effort.is_empty() {
                vec![p.model.clone()]
            } else {
                vec![format!("{} · {}", p.model, p.effort)]
            }
        })
    };
    named::changed(before, after)
        .into_iter()
        .map(|id| json!({"name":id,"before":label(before.get(id)),"after":label(after.get(id))}))
        .collect()
}

struct Stage {
    edits: Vec<Edit>,
    digest: Sha256,
    upload: Picks,
    report: Value,
}

// Compare the effective level of the installed desktop menu. A dynamic
// catalog expands the startup model, while a full pinned menu can contain
// only its bare ID. Neither case should invent an edit on the next sync.
fn incoming_selection(
    root: &Path,
    cfg: &Config,
    catalog: &Catalog,
    client: Client,
    pick: &mut Pick,
) -> Result<Selection> {
    let inspect_pick =
        |level: Option<&str>| inspect(root, cfg, catalog, client, Some((&pick.model, level)));
    if client == Client::Antigravity && pick.effort.is_empty() {
        let start = antigravity::start_model(cfg, catalog, &pick.model, None)?;
        if let Some(level) = start
            .strip_prefix(&pick.model)
            .and_then(|tail| tail.strip_prefix(':'))
            && let Ok(selection) = inspect_pick(Some(level))
        {
            pick.effort = level.to_owned();
            return Ok(selection);
        }
        return inspect_pick(None);
    }
    inspect_pick(effort_field(client).then_some(pick.effort.as_str()))
}

fn stage(
    root: &Path,
    transfer: &Transfer<'_>,
    remote_fields: &BTreeMap<String, String>,
    subagent: Option<&Value>,
    legacy: bool,
    clients: &[Client],
) -> Result<Stage> {
    let cfg = config::load(root)?;
    let groups = cfg.resolved_groups();
    let private = crate::gateway::PrivateRoutes::new(&cfg, &groups);
    let (listed, catalog) = listed_models(&cfg, &groups)?;
    let listed = listed.into_iter().collect::<HashSet<_>>();
    let path = native_settings::path(&root.join(format!("agent-sync-{}.json", transfer.identity)))?;
    let original = native_settings::read(&path)?;
    let base = named::baseline(&path, config::MAX_CONFIG)?;
    let mut local = Picks::new();
    let mut remote = Picks::new();
    let mut skipped = BTreeSet::new();
    let mut pending = BTreeMap::new();
    let scheduled = transfer.active.is_some() && transfer.revision.is_none();
    let portable = |id: &str| {
        let model = listed.get(id).cloned().or_else(|| {
            groups
                .client_reference(&cfg, id)
                .filter(|m| listed.contains(m))
        })?;
        (!private.contains(&model)).then_some(model)
    };
    for &client in clients {
        transfer.check()?;
        let id = client.id();
        let incoming = remote_fields.get(&format!("{id}.model"));
        // A new installation needs a reviewed first merge. Disconnecting a
        // client never deletes a selection that another machine still uses.
        if scheduled && !base.contains_key(id) {
            if incoming.is_some() || inspect(root, &cfg, &catalog, client, None).is_ok() {
                skipped.insert(id);
            }
            continue;
        }
        if incoming.is_none()
            && (base.contains_key(id) || remote_fields.contains_key(&format!("{id}.effort")))
        {
            skipped.insert(id);
            continue;
        }
        let mut target = if let Some(value) = incoming {
            let Some(model) = value.strip_prefix(prefix(client, legacy)) else {
                skipped.insert(id);
                continue;
            };
            let Some(model) = portable(model) else {
                skipped.insert(id);
                continue;
            };
            let effort = remote_fields
                .get(&format!("{id}.effort"))
                .cloned()
                .unwrap_or_default();
            if !effort.is_empty() && config::effort::rank(&effort).is_none() {
                skipped.insert(id);
                continue;
            }
            Some(Pick { model, effort })
        } else {
            None
        };
        // Validate the remote menu before conflict detection. An unsupported
        // selection must not block independent changes to other clients.
        let selected = match &mut target {
            Some(pick) => incoming_selection(root, &cfg, &catalog, client, pick),
            None => inspect(root, &cfg, &catalog, client, None),
        };
        let Ok(current) = selected else {
            if incoming.is_some() || base.contains_key(id) {
                skipped.insert(id);
            }
            continue;
        };
        if current.model.is_empty() && base.contains_key(id)
            || !current.model.is_empty()
                && (!listed.contains(&current.model) || private.contains(&current.model))
        {
            skipped.insert(id);
            continue;
        }
        if let Some(pick) = target {
            remote.insert(id.into(), pick);
            pending.insert(id, current.edits);
        }
        if !current.model.is_empty() {
            local.insert(
                id.into(),
                Pick {
                    model: current.model,
                    effort: current.effort.unwrap_or_default(),
                },
            );
        }
    }
    // An explicit empty value clears the route. Absence must never clear
    // an existing choice or overwrite an unknown field on another device.
    if clients.contains(&Client::Agy)
        && (subagent.is_some() || !cfg.agy_subagent.is_empty() || base.contains_key(SUBAGENT))
    {
        // Magpie stores this field without a launcher prefix. The route is
        // independent of the saved lead's pinned menu and reasoning level.
        let route = |id: &str| -> Option<Pick> {
            let model = if id.is_empty() {
                String::new()
            } else {
                portable(id)?
            };
            Some(Pick {
                model,
                effort: String::new(),
            })
        };
        let agreed = base.contains_key(SUBAGENT);
        let incoming = subagent.and_then(Value::as_str);
        let connected = local.contains_key("agy")
            || inspect(root, &cfg, &catalog, Client::Agy, None)
                .is_ok_and(|s| listed.contains(&s.model));
        let target = incoming.and_then(route);
        if connected
            && (!scheduled || agreed)
            && (target.is_some() || subagent.is_none() && !agreed)
            && let Some(current) = route(&cfg.agy_subagent)
        {
            local.insert(SUBAGENT.into(), current);
            if let Some(target) = target {
                remote.insert(SUBAGENT.into(), target);
            }
        } else if agreed
            || !cfg.agy_subagent.is_empty()
            || incoming.is_some_and(|id| id.contains('/'))
        {
            skipped.insert(SUBAGENT);
        }
    }
    // On first connection show the remote default as a proposed local edit.
    // Every later sync compares against the last agreed model and level.
    let mut comparison = base.clone();
    for (id, digest) in named::fingerprint(&local)? {
        if remote.contains_key(&id) {
            comparison.entry(id).or_insert(digest);
        }
    }
    let mut merged = named::merge(&local, &remote, &comparison, "client selection")?;
    let mut edits = Vec::new();
    let mut paths = HashSet::new();
    if let Some(route) = merged.get(SUBAGENT)
        && local.get(SUBAGENT) != Some(route)
    {
        let file = native_settings::path(&root.join("settings.json"))?;
        let before = native_settings::read(&file)?.context("missing gateway settings")?;
        let mut next = Config::parse(&before)?;
        ensure!(
            next.to_json()? == cfg.to_json()?,
            "gateway settings changed during sync"
        );
        next.agy_subagent.clone_from(&route.model);
        next.validate()?;
        paths.insert(file.clone());
        edits.push(Edit {
            file,
            before: Some(before),
            updated: String::from_utf8(config::settings_bytes(&next)?)?,
        });
    }
    for (id, changes) in pending {
        if local.get(id) == merged.get(id) {
            continue;
        }
        for edit in changes {
            ensure!(
                paths.insert(edit.file.clone()),
                "two clients share a settings file"
            );
            ensure!(
                edit.updated.len() <= config::MAX_CONFIG,
                "native settings exceed 1 MiB"
            );
            edits.push(edit);
        }
    }
    let mut next = base.clone();
    next.extend(named::fingerprint(&merged)?);
    if next != base {
        edits.push(Edit {
            file: path,
            before: original,
            updated: nextjson::to_string(&next).map_err(anyhow::Error::msg)?,
        });
    }
    let report = json!({"upload":named::changed(&remote,&merged),"download":named::changed(&local,&merged),"skipped":skipped,"localChanges":changes(&local,&merged),"remoteChanges":changes(&remote,&merged)});
    let mut digest = Sha256::new()
        .chain_update(b"crabforge/agents/v1\0")
        .chain_update(&transfer.identity)
        .chain_update(Sha256::digest(cfg.to_json()?));
    for value in [json!(base), json!(local), json!(merged), report.clone()] {
        digest.update(Sha256::digest(value.to_string()));
    }
    for edit in &edits {
        digest.update(Sha256::digest(edit.file.as_os_str().as_encoded_bytes()));
        digest.update(Sha256::digest(edit.before.as_deref().unwrap_or_default()));
        digest.update(Sha256::digest(&edit.updated));
    }
    merged.retain(|id, p| remote.get(id) != Some(p));
    Ok(Stage {
        edits,
        digest,
        upload: merged,
        report,
    })
}

pub(crate) fn sync(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    sync_clients(root, transfer, &clients().collect::<Vec<_>>())
}

fn sync_clients(root: &Path, transfer: &Transfer<'_>, clients: &[Client]) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let legacy = bundle.format == format!("{}-backup", config::LEGACY_FORMAT_PREFIX);
    let mut map = match bundle.sections.remove("agents") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map,
        _ => bail!("invalid remote agents section"),
    };
    let fields = fields(&map)?;
    let lock = || -> Result<_> {
        Ok((
            native_settings::lock_while(root, transfer.active)?,
            config::settings_lock_while(root, transfer.active)?,
        ))
    };
    let Stage {
        edits,
        digest,
        upload,
        mut report,
    } = {
        let _locks = lock()?;
        stage(root, transfer, &fields, map.get(SUBAGENT), legacy, clients)?
    };
    let revision = bundle.revision(transfer, digest.clone());
    ensure!(
        transfer.revision.is_none_or(|r| r == revision),
        "client selections changed, preview the sync again"
    );
    report
        .as_object_mut()
        .unwrap()
        .insert("revision".into(), json!(revision));
    report
        .as_object_mut()
        .unwrap()
        .insert("applied".into(), json!(transfer.applying()));
    if !transfer.applying() {
        return Ok(report);
    }
    drop(edits);
    let original_route = map.get(SUBAGENT).cloned();
    if !upload.is_empty() {
        for (id, pick) in upload {
            if id == SUBAGENT {
                map.insert(id, json!(pick.model));
                continue;
            }
            let client = Client::parse(&id)?;
            map.insert(
                format!("{id}.model"),
                json!(format!("{}{}", prefix(client, legacy), pick.model)),
            );
            if effort_field(client) {
                map.insert(format!("{id}.effort"), json!(pick.effort));
            }
        }
        bundle.upload(transfer, "agents", Value::Object(map))?;
    }
    let _locks = lock()?;
    let current = stage(
        root,
        transfer,
        &fields,
        original_route.as_ref(),
        legacy,
        clients,
    )?;
    ensure!(
        current.digest.finalize() == digest.finalize(),
        "local client selections changed during sync"
    );
    transfer.check()?;
    profiles::commit(&current.edits)?;
    Ok(report)
}

#[cfg(test)]
mod tests;
