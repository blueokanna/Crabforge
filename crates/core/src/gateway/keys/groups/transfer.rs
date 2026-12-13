//! Encrypted account group transfer. Group membership can grant access, so
//! a matching provider or login name alone is never enough to restore it.
use super::{FILE, Groups, MAX_BYTES, accounts, config, encode, load, read, validate};
use crate::{
    backup_sync::{Options, Transfer, named},
    subscription_plugins,
};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Write, path::Path};
use zeroize::Zeroizing;

const SECTION: &str = "crabforgeAccountGroups";

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Archive {
    salt: String,
    groups: Groups,
}

impl Archive {
    fn empty() -> Result<Self> {
        Ok(Self {
            salt: super::super::random::<32>()?,
            groups: Groups::new(),
        })
    }

    fn decode(value: Value) -> Result<Self> {
        let archive: Self = nextjson::from_value(value)
            .map_err(|_| anyhow::anyhow!("invalid account group archive"))?;
        ensure!(
            archive.salt.len() == 64 && archive.salt.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid account group salt"
        );
        encode(&archive.groups)?;
        Ok(archive)
    }
}

// Translate only fingerprints of the exact same provider credential. The
// portable fingerprint uses a random salt inside the encrypted document.
fn translate(root: &Path, groups: &Groups, salt: &str, export: bool) -> Result<Groups> {
    validate(groups)?;
    if groups.is_empty() {
        return Ok(Groups::new());
    }
    let cfg = config::load(root)?;
    let token = Zeroizing::new(config::token(root)?);
    let mut mappings = BTreeMap::new();
    let mut plugins = BTreeMap::new();
    let mut output = Groups::new();
    for (name, members) in groups {
        let target = output.entry(name.clone()).or_default();
        for (pin, revision) in members {
            let (provider, id) = pin.split_once('/').context("invalid account pin")?;
            let provider = cfg
                .former_providers
                .get(provider)
                .map_or(provider, String::as_str);
            let p = cfg
                .providers
                .iter()
                .find(|p| p.id == provider && !p.owner_only())
                .context("missing account group provider")?;
            let translated = if let Some(plugin) = &p.subscription_plugin {
                if !plugins.contains_key(plugin) {
                    plugins.insert(
                        plugin,
                        subscription_plugins::account_revisions(root, plugin)?,
                    );
                }
                ensure!(
                    plugins[plugin].get(id) == Some(revision),
                    "subscription identity changed in account group {name}"
                );
                format!("{provider}/{id}")
            } else {
                ensure!(
                    revision == "key" && !p.key_env.is_empty(),
                    "missing account group credential"
                );
                if !mappings.contains_key(provider) {
                    let key = Zeroizing::new(
                        config::provider_key(root, &p.key_env)?
                            .context("provider credential unavailable")?,
                    );
                    let local = accounts::fingerprint(&token, &key);
                    let portable = accounts::fingerprint(salt, &key);
                    mappings.insert(
                        provider,
                        if export {
                            (local, portable)
                        } else {
                            (portable, local)
                        },
                    );
                }
                let (expected, new) = &mappings[provider];
                ensure!(
                    id == expected,
                    "provider credential changed in account group {name}"
                );
                format!("{provider}/{new}")
            };
            ensure!(
                target.insert(translated, revision.clone()).is_none(),
                "duplicate account after provider rename"
            );
        }
    }
    Ok(output)
}

pub fn export(root: &Path, destination: &Path, passphrase: &str) -> Result<Value> {
    let mut archive = Archive::empty()?;
    {
        let _guard = config::settings_lock(root)?;
        archive.groups = translate(root, &read(root)?, &archive.salt, true)?;
    }
    let bundle = BTreeMap::from([
        ("version".to_owned(), json!(2)),
        (SECTION.to_owned(), json!(archive)),
    ]);
    let bytes = config::encode_backup(&bundle, passphrase, "crabforge-backup".into())?;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(destination).map_err(|e| e.error)?;
    Ok(json!({"exported":archive.groups.len()}))
}

pub fn import(root: &Path, source: &Path, passphrase: &str, apply: bool) -> Result<Value> {
    import_file(root, source, passphrase, apply, None)
}

pub fn import_reviewed(
    root: &Path,
    source: &Path,
    passphrase: &str,
    revision: Option<&str>,
) -> Result<Value> {
    import_file(root, source, passphrase, revision.is_some(), revision)
}

fn changes(previous: &Groups, next: &Groups) -> Vec<Value> {
    let pins = |group: Option<&BTreeMap<String, String>>| {
        group.map(|members| members.keys().cloned().collect::<Vec<_>>())
    };
    named::changed(previous,next).into_iter()
        .map(|name|json!({"name":name,"before":pins(previous.get(name)),"after":pins(next.get(name))})).collect()
}

fn import_file(
    root: &Path,
    source: &Path,
    passphrase: &str,
    apply: bool,
    expected: Option<&str>,
) -> Result<Value> {
    let value = config::open_import_backup(source, passphrase)?
        .remove(SECTION)
        .context("backup has no Crabforge account groups")?;
    let archive = Archive::decode(value)?;
    let _guard = config::settings_lock(root)?;
    let mut local = read(root)?;
    let original = local.clone();
    let mut added = Vec::new();
    for (name, group) in translate(root, &archive.groups, &archive.salt, false)? {
        if let Some(previous) = local.get(&name) {
            ensure!(previous == &group, "conflicting account group {name}");
        } else {
            added.push(name.clone());
            local.insert(name, group);
        }
    }
    let bytes = encode(&local)?;
    let revision = hex::encode(
        Sha256::new()
            .chain_update(encode(&original)?)
            .chain_update(&bytes)
            .finalize(),
    );
    ensure!(
        expected.is_none_or(|v| v == revision),
        "account groups changed, preview the import again"
    );
    if apply && !added.is_empty() {
        config::replace_contents(&root.join(FILE), &bytes, None)?;
    }
    Ok(
        json!({"added":added,"applied":apply,"revision":revision,"localChanges":changes(&original,&local)}),
    )
}

fn check_references(root: &Path, groups: &Groups) -> Result<()> {
    for key in load(root)? {
        for name in key
            .accounts
            .keys()
            .filter_map(|v| v.trim_start_matches('!').strip_prefix('@'))
        {
            ensure!(
                groups.contains_key(name),
                "cannot remove a referenced account group"
            );
        }
    }
    Ok(())
}

pub fn synchronize(
    root: &Path,
    url: &str,
    user: &str,
    password: &str,
    passphrase: &str,
    apply: Option<&str>,
) -> Result<Value> {
    sync(
        root,
        &Transfer::new(&Options {
            url,
            user,
            password,
            passphrase,
            revision: apply,
        })?,
    )
}

pub(crate) fn sync(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let server = &transfer.identity;
    let passphrase = transfer.passphrase;
    let path = root.join(format!("gateway-group-sync-{server}.json"));
    let document = transfer.store.read()?;
    transfer.check()?;
    let (format, mut bundle) = match &document {
        Some(doc) => config::decode_backup(&doc.content, passphrase)?,
        None => (
            "crabforge-backup".into(),
            BTreeMap::from([("version".into(), json!(2))]),
        ),
    };
    let base = named::baseline(&path, MAX_BYTES)?;
    let mut archive = match bundle.remove(SECTION) {
        Some(value) => Archive::decode(value)?,
        None => {
            ensure!(base.is_empty(), "remote account group section disappeared");
            Archive::empty()?
        }
    };
    let local = read(root)?;
    let remote = translate(root, &archive.groups, &archive.salt, false)?;
    let merged = named::merge(&local, &remote, &base, "account group")?;
    let bytes = encode(&merged)?;
    let upload = merged != remote;
    let download = merged != local;
    let portable = translate(root, &merged, &archive.salt, true)?;
    check_references(root, &merged)?;
    let mut digest = Sha256::new()
        .chain_update(server)
        .chain_update(encode(&local)?)
        .chain_update(&bytes)
        .chain_update(nextjson::to_vec(&base).map_err(anyhow::Error::msg)?);
    if let Some(doc) = &document {
        digest.update(Sha256::digest(&doc.content));
        digest.update(doc.version.as_deref().unwrap_or_default());
    }
    let revision = transfer.reviewed_revision(hex::encode(digest.finalize()));
    let report = json!({"revision":revision,"applied":transfer.applying(),"upload":named::changed(&remote,&merged),"download":named::changed(&local,&merged),
        "localChanges":changes(&local,&merged),"remoteChanges":changes(&remote,&merged)});
    if !transfer.applying() {
        return Ok(report);
    }
    ensure!(
        transfer
            .revision
            .is_none_or(|expected| expected == revision),
        "account groups changed, preview the sync again"
    );
    // Do not hold the settings lock while the network or KDF is active.
    if upload {
        archive.groups = portable;
        bundle.insert(SECTION.into(), json!(archive));
        let encrypted = config::encode_backup(&bundle, passphrase, format)?;
        transfer.write(document.as_ref(), &encrypted)?;
    }
    let _guard = config::settings_lock_while(root, transfer.active)?;
    ensure!(
        read(root)? == local && named::baseline(&path, MAX_BYTES)? == base,
        "local account groups changed during sync"
    );
    check_references(root, &merged)?;
    ensure!(
        translate(root, &archive.groups, &archive.salt, false)? == merged,
        "credential changed during sync"
    );
    transfer.check()?;
    if download {
        config::replace_contents(&root.join(FILE), &bytes, None)?;
    }
    let next = named::fingerprint(&merged)?;
    if next != base {
        let state = nextjson::to_vec(&next).map_err(anyhow::Error::msg)?;
        config::replace_contents(&path, &state, None)?;
    }
    Ok(report)
}
