//! Per-device, per-day exchange. Nothing downloaded enters the local ledger,
//! quota admission, per-key accounting, or a subsequent upload.
pub(crate) mod quotas;
#[cfg(test)]
mod tests;
mod wire;

use super::{DAYS, MAX_DAY, Row, first_day, open_file, today};
use crate::{
    backup_store::{
        Document,
        usage::{Files, Object},
    },
    backup_sync::Transfer,
    config::{self, DataCipher},
};
use anyhow::{Context, Result, ensure};
use flate2::{Compression, bufread::GzDecoder, write::GzEncoder};
use jiff::{Span, civil::Date};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use ring::hmac;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    time::UNIX_EPOCH,
};
use zeroize::Zeroizing;

const FOLDER: &str = "usage-others";
const INDEX: &str = "index.json";
const INDEX_LIMIT: usize = 4 * 1024 * 1024;
const TOTAL_LIMIT: usize = 512 * 1024 * 1024;
const RETENTION: i64 = 90;
const MAX_IDENTIFIERS: usize = 65_536;

#[derive(NsonSerialize, NsonDeserialize, Default)]
struct Index {
    destination: String,
    device: String,
    saved_revision: Option<String>,
    entries: BTreeMap<String, Entry>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    proof: Option<String>,
}

impl Index {
    fn encode(&self) -> Result<Vec<u8>> {
        let bytes = nextjson::to_vec(self).map_err(anyhow::Error::msg)?;
        ensure!(
            self.entries.len() <= 4096 && bytes.len() <= INDEX_LIMIT,
            "usage index too large"
        );
        Ok(bytes)
    }

    // The downloaded file hash alone cannot authenticate its association with
    // a particular destination, revision, object name and remote version.
    fn authenticated(&mut self, publisher: &Publisher) -> Result<bool> {
        let Some(proof) = self.proof.take() else {
            return Ok(false);
        };
        Ok(publisher.proof("crabforge/usage-index/v1", &self.encode()?) == proof)
    }

    fn signed(&mut self, publisher: &Publisher) -> Result<Vec<u8>> {
        self.proof = None;
        self.proof = Some(publisher.proof("crabforge/usage-index/v1", &self.encode()?));
        self.encode()
    }
}

#[derive(NsonSerialize, NsonDeserialize, Clone)]
struct Entry {
    version: String,
    digest: String,
    size: usize,
    // Only present for our own files. A downloaded cache is never uploadable.
    source: Option<String>,
}

fn hash(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn computer(root: &Path) -> Result<String> {
    let bytes = config::private_file(root, "usage-computer.json", || {
        let mut id = [0; 8];
        getrandom::fill(&mut id).map_err(anyhow::Error::msg)?;
        Ok(json!({"id":hex::encode(id)}).to_string().into_bytes())
    })?;
    let value = crate::json::unique_object(&bytes).context("invalid usage device file")?;
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .context("missing usage device ID")?;
    ensure!(
        Object::parse(&format!("{id}.magpie-quotas")).is_some(),
        "invalid usage device ID"
    );
    Ok(id.to_owned())
}

fn lock(folder: &Path) -> Result<File> {
    let file = open_file(&folder.join(".snapshot.lock"), true)?.context("missing snapshot lock")?;
    file.lock()?;
    Ok(file)
}

fn read(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let Some(file) = open_file(path, false)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "usage file exceeds size limit");
    Ok(Some(bytes))
}

fn load(folder: &Path) -> Result<Index> {
    let Some(bytes) = read(&folder.join(INDEX), INDEX_LIMIT)? else {
        return Ok(Index::default());
    };
    let index: Index = nextjson::from_value(
        crate::json::unique_object_with_limit(&bytes, 65536).context("invalid usage index")?,
    )
    .map_err(|_| anyhow::anyhow!("invalid usage index"))?;
    let mut total = 0;
    ensure!(index.entries.len() <= 4096, "too many shared usage files");
    for (name, entry) in &index.entries {
        let file = Object::parse(name).context("invalid usage index entry")?;
        ensure!(
            (file.device == index.device) == entry.source.is_some()
                && entry.size <= MAX_DAY as usize
                && entry.digest.len() == 64
                && entry.digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid usage index"
        );
        if entry.source.is_none() {
            total += entry.size;
            ensure!(total <= TOTAL_LIMIT, "shared usage exceeds size limit");
        }
    }
    Ok(index)
}

fn report_index(root: &Path, folder: &Path) -> Result<Index> {
    let mut index = load(folder)?;
    // A missing proof cannot distinguish an older cache from one whose
    // signature was removed. A sync can reauthenticate both from storage.
    if !index.entries.is_empty() {
        ensure!(
            index.authenticated(&Publisher::load(root)?)?,
            "shared usage index is unverified, sync usage again"
        );
    }
    Ok(index)
}

fn compress(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?)
}

// Everyone with the shared passphrase can create valid data envelopes. Only
// replace or expire objects this installation actually published. Gzip's
// optional comment keeps that proof inside the ciphertext and out of the JSON.
struct Publisher(hmac::Key);

impl Publisher {
    fn load(root: &Path) -> Result<Self> {
        let key = Zeroizing::new(config::private_file(root, "usage-publisher.key", || {
            let mut secret = vec![0; 32];
            getrandom::fill(&mut secret).map_err(anyhow::Error::msg)?;
            Ok(secret)
        })?);
        ensure!(key.len() == 32, "invalid usage publisher key");
        Ok(Self(hmac::Key::new(hmac::HMAC_SHA256, &key)))
    }

    fn proof(&self, name: &str, plain: &[u8]) -> String {
        let mut mac = hmac::Context::with_key(&self.0);
        mac.update(name.as_bytes());
        mac.update(&[0]);
        mac.update(plain);
        hex::encode(mac.sign())
    }

    fn pack(&self, name: &str, plain: &[u8]) -> Result<Vec<u8>> {
        let mut encoder = flate2::GzBuilder::new()
            .comment(self.proof(name, plain))
            .write(Vec::new(), Compression::fast());
        encoder.write_all(plain)?;
        Ok(encoder.finish()?)
    }

    fn verify(&self, name: &str, compressed: &[u8], plain: &[u8]) -> Result<()> {
        let decoder = GzDecoder::new(compressed);
        ensure!(
            decoder.header().and_then(|h| h.comment()) == Some(self.proof(name, plain).as_bytes()),
            "remote usage file belongs to another installation"
        );
        Ok(())
    }
}

fn decompress(bytes: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut decoder = GzDecoder::new(bytes);
    let mut plain = Vec::new();
    (&mut decoder)
        .take(limit as u64 + 1)
        .read_to_end(&mut plain)?;
    ensure!(
        plain.len() <= limit && decoder.into_inner().is_empty(),
        "invalid or oversized compressed usage file"
    );
    Ok(plain)
}

fn cached(folder: &Path, entry: &Entry) -> Result<Vec<u8>> {
    let bytes = read(&folder.join(&entry.digest), MAX_DAY as usize + 1024 * 1024)?
        .context("missing shared usage file")?;
    ensure!(hash(&bytes) == entry.digest, "shared usage cache changed");
    let data = decompress(&bytes, entry.size)?;
    ensure!(data.len() == entry.size, "incomplete usage cache");
    Ok(data)
}

fn clean(folder: &Path, index: &Index) -> Result<()> {
    let keep: BTreeSet<_> = index
        .entries
        .values()
        .filter(|e| e.source.is_none())
        .map(|e| e.digest.as_str())
        .collect();
    for item in fs::read_dir(folder)? {
        let item = item?;
        let name = item.file_name();
        if let Some(name) = name.to_str()
            && name.len() == 64
            && name.bytes().all(|b| b.is_ascii_hexdigit())
            && !keep.contains(name)
            && item.file_type()?.is_file()
        {
            fs::remove_file(item.path())?;
        }
    }
    Ok(())
}

pub(crate) fn forget(root: &Path, destination: Option<&str>) -> Result<()> {
    if !root.join(FOLDER).try_exists()? {
        return Ok(());
    }
    let folder = config::private_subdirectories(root, &[FOLDER])?;
    let _lock = lock(&folder)?;
    if folder.join(INDEX).try_exists()? {
        if load(&folder).is_ok_and(|index| match destination {
            Some(destination) => index.destination != destination,
            None => index.saved_revision.is_none(),
        }) {
            return Ok(());
        }
        fs::remove_file(folder.join(INDEX))?;
    }
    clean(&folder, &Index::default())
}

struct Upload {
    file: Object,
    version: Option<String>,
    remove: bool,
}

fn change(name: &str, old: Option<&Entry>, new: Option<&Entry>) -> Value {
    let summary = |entry: &Entry| format!("{} B · {}", entry.size, &entry.digest[..12]);
    json!({"name":name,"before":old.into_iter().map(summary).collect::<Vec<_>>(),"after":new.into_iter().map(summary).collect::<Vec<_>>()})
}

fn stamp(root: &Path, day: Date, settings: &str) -> Result<Option<String>> {
    let Some(file) = open_file(&root.join("usage").join(format!("{day}.jsonl")), false)? else {
        return Ok(None);
    };
    let metadata = file.metadata()?;
    let time = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_nanos();
    Ok(Some(format!("{settings}:{}:{time}", metadata.len())))
}

pub(crate) fn api_provider(p: &config::Provider) -> bool {
    !p.owner_only()
        && p.subscription_plugin.is_none()
        && p.web_site.is_none()
        && !p.remote_gateway
        && p.offline_gguf.is_none()
}

/// Build a complete snapshot before any remote write. A failed transfer can
/// leave verified objects on the server, but never a half-published report.
pub(crate) fn sync(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let files = Files::new(&transfer.store, transfer.active)?;
    let cfg = config::load(root)?;
    ensure!(
        cfg.usage_history,
        "enable usage history before synchronizing usage"
    );
    let settings = hash(cfg.to_json()?);
    let providers = cfg
        .providers
        .iter()
        .filter(|p| api_provider(p) && wire::label(&p.id))
        .map(|p| p.id.as_str())
        .collect::<BTreeSet<_>>();
    let id = computer(root)?;
    let publisher = Publisher::load(root)?;
    let folder = config::private_subdirectories(root, &[FOLDER])?;
    config::private_subdirectories(root, &["usage"])?;
    let mut previous = load(&folder)?;
    let authenticated = previous.authenticated(&publisher)?;
    let mut next = Index {
        destination: transfer.identity.clone(),
        device: id.clone(),
        saved_revision: transfer.saved_revision.clone(),
        ..Default::default()
    };
    let same_destination = previous.destination == next.destination && previous.device == id;
    let mut old = previous.entries;
    let mut cipher = DataCipher::new(transfer.passphrase)?;
    let listing = files.list()?;
    let missing = listing.is_none();
    let mut listed = listing.unwrap_or_default();
    let end = today();
    let first = first_day(end, DAYS)?;
    let expired = end.checked_sub(Span::new().days(RETENTION - 1))?;
    let staging = transfer
        .applying()
        .then(|| tempfile::tempdir_in(&folder))
        .transpose()?;
    let mut uploads = Vec::new();
    let mut remote = Vec::new();
    let mut local = Vec::new();
    if !same_destination {
        for (name, entry) in &old {
            if entry.source.is_none() {
                local.push(change(name, Some(entry), None));
            }
        }
        old.clear();
    }
    let mut digest = Sha256::new()
        .chain_update(b"usage-v1")
        .chain_update(&id)
        .chain_update(&transfer.identity)
        .chain_update(&settings);
    let reuse = authenticated
        && same_destination
        && transfer.revision.is_none()
        && next.saved_revision.is_some()
        && previous.saved_revision == next.saved_revision
        && listed.iter().any(|(file, version)| {
            !version.is_empty() && old.get(&file.name()).is_some_and(|e| &e.version == version)
        });
    let mut received = 0;
    let mut assembled = 0;
    let mut expanded = 0;
    let mut fetch = |file: &Object| -> Result<(Vec<u8>, Option<String>)> {
        let doc = files.read(file)?;
        received += doc.content.len();
        ensure!(
            received <= TOTAL_LIMIT,
            "usage download exceeds transfer limit"
        );
        let compressed = cipher.open(&doc.content)?;
        let plain = decompress(&compressed, (MAX_DAY as usize).min(TOTAL_LIMIT - expanded))?;
        expanded += plain.len();
        if file.device == id {
            publisher.verify(&file.name(), &compressed, &plain)?;
        }
        Ok((plain, doc.version))
    };
    // Even when only old foreign files remain, do not start a second
    // passphrase in an existing collection without authenticating a file.
    if !reuse
        && !listed.is_empty()
        && listed.keys().all(|file| {
            file.device != id && file.date.is_some_and(|date| date < first || date > end)
        })
    {
        fetch(listed.first_key_value().unwrap().0)?;
    }
    let mut observed = BTreeMap::new();
    let mut downloaded = false;
    for (file, version) in listed.extract_if(.., |file, _| file.device != id) {
        if file.date.is_some_and(|date| date < first || date > end) {
            continue;
        }
        transfer.check()?;
        let name = file.name();
        let prior = old.remove(&name);
        let entry = if reuse
            && !version.is_empty()
            && let Some(entry) = &prior
            && version == entry.version
            && read(&folder.join(&entry.digest), MAX_DAY as usize + 1024 * 1024)?
                .is_some_and(|bytes| hash(bytes) == entry.digest)
        {
            entry.clone()
        } else {
            downloaded = true;
            let (plain, tag) = fetch(&file)?;
            if let Some(tag) = &tag
                && version.starts_with('"')
            {
                ensure!(*tag == version, crate::backup_store::Changed);
            }
            let data = match file.date {
                Some(date) => wire::normalize(&plain, &file.device, date)?,
                None => quotas::normalize(&plain)?,
            };
            let bytes = compress(&data)?;
            let entry = Entry {
                version: tag.unwrap_or_default(),
                digest: hash(&bytes),
                size: data.len(),
                source: None,
            };
            if let Some(stage) = &staging {
                config::replace_contents(&stage.path().join(&entry.digest), &bytes, None)?;
            }
            entry
        };
        observed.insert(file, version);
        assembled += entry.size;
        ensure!(assembled <= TOTAL_LIMIT, "shared usage exceeds size limit");
        if prior.as_ref().is_none_or(|e| e.digest != entry.digest) {
            local.push(change(&name, prior.as_ref(), Some(&entry)));
        }
        next.entries.insert(name, entry);
    }
    for (name, entry) in &old {
        if entry.source.is_none() {
            local.push(change(name, Some(entry), None));
        }
    }
    // Days no longer kept locally remain online for Magpie's full 90 days.
    // The device that wrote a day is the only one allowed to expire it.
    let mut candidates = listed.keys().cloned().collect::<BTreeSet<_>>();
    let mut date = first;
    while date <= end {
        candidates.insert(Object {
            device: id.clone(),
            date: Some(date),
        });
        date = date.tomorrow()?;
    }
    let mut quota = quotas::own(root, &providers)?;
    if quota.is_none() && listed.keys().any(|object| object.date.is_none()) {
        quota = Some(b"{}".to_vec());
    }
    if quota.is_some() {
        candidates.insert(Object {
            device: id.clone(),
            date: None,
        });
    }
    for file in candidates {
        transfer.check()?;
        let name = file.name();
        let last = old.get(&name);
        let tag = listed.get(&file);
        let remove = file.date.is_some_and(|day| day < expired);
        let source = match file.date {
            Some(date) if (first..=end).contains(&date) => stamp(root, date, &settings)?,
            Some(_) => None,
            None => quota.as_ref().map(hash),
        };
        if reuse
            && !remove
            && let Some(last) = last
            && tag.is_some_and(|v| !v.is_empty() && *v == last.version)
            && (source.is_none() || source == last.source)
        {
            next.entries.insert(name, last.clone());
            continue;
        }
        let prior = if tag.is_some() {
            let (data, version) = fetch(&file)?;
            if let Some(day) = file.date {
                wire::normalize(&data, &id, day)?;
            } else {
                quotas::normalize(&data)?;
            }
            Some(Entry {
                version: version.unwrap_or_default(),
                digest: hash(&data),
                size: data.len(),
                source: Some(String::new()),
            })
        } else {
            None
        };
        let data = match file.date {
            Some(date) if source.is_some() => wire::own(root, date, &id, &providers)?,
            Some(_) => None,
            None => quota.clone(),
        };
        let entry = if let Some(data) = data {
            let entry = Entry {
                version: prior
                    .as_ref()
                    .map(|e| e.version.clone())
                    .unwrap_or_default(),
                digest: hash(&data),
                size: data.len(),
                source,
            };
            if prior.as_ref().is_some_and(|e| e.digest == entry.digest) {
                next.entries.insert(name, entry);
                continue;
            }
            if let Some(stage) = &staging {
                config::replace_contents(
                    &stage.path().join(&name),
                    &publisher.pack(&name, &data)?,
                    None,
                )?;
            }
            Some(entry)
        } else if remove {
            None
        } else {
            if let Some(prior) = prior {
                next.entries.insert(name, prior);
            }
            continue;
        };
        let version = prior.as_ref().map(|entry| entry.version.clone());
        ensure!(
            version.as_ref().is_none_or(|v| !v.is_empty()),
            "updating usage requires a strong ETag"
        );
        if let Some(prior) = &prior {
            digest.update(&prior.digest);
            digest.update(&prior.version);
        }
        remote.push(change(&name, prior.as_ref(), entry.as_ref()));
        if let Some(entry) = entry {
            next.entries.insert(name, entry);
        }
        uploads.push(Upload {
            file,
            version,
            remove,
        });
    }
    // A new schedule revision is generated only at apply. The previous
    // schedule is already bound by Transfer::reviewed_revision.
    let saved_revision = next.saved_revision.take();
    digest.update(next.encode()?);
    next.saved_revision = saved_revision;
    digest.update(json!([local, remote]).to_string());
    let revision = transfer.reviewed_revision(hex::encode(digest.finalize()));
    ensure!(
        transfer.revision.is_none_or(|v| v == revision),
        "usage changed, preview the sync again"
    );
    let report = json!({"applied":transfer.applying(),"revision":revision,"localChanges":local,"remoteChanges":remote});
    let Some(stage) = staging else {
        return Ok(report);
    };
    let check = || -> Result<()> {
        transfer.check()?;
        ensure!(
            hash(config::load(root)?.to_json()?) == settings && computer(root)? == id,
            "usage settings changed during sync"
        );
        Ok(())
    };
    check()?;
    if missing && !uploads.is_empty() {
        files.create()?;
    }
    let mut sent = 0;
    let check_listing = downloaded || !uploads.is_empty() && !observed.is_empty();
    for Upload {
        file,
        version,
        remove,
    } in uploads
    {
        let previous = version.map(|version| Document {
            version: Some(version),
            content: vec![],
        });
        let name = file.name();
        if remove {
            check()?;
            files.remove(&file, previous.as_ref().context("missing usage version")?)?;
        } else {
            let packed = read(&stage.path().join(&name), MAX_DAY as usize + 1024 * 1024)?
                .context("missing staged usage")?;
            let bytes = cipher.seal(Zeroizing::new(packed))?;
            sent += bytes.len();
            ensure!(sent <= TOTAL_LIMIT, "usage upload exceeds transfer limit");
            check()?;
            if transfer.revision.is_some() {
                let current = match file.date {
                    Some(day) => stamp(root, day, &settings)?,
                    None => Some(hash(
                        quotas::own(root, &providers)?.unwrap_or_else(|| b"{}".to_vec()),
                    )),
                };
                ensure!(
                    current == next.entries[&name].source,
                    "usage changed, preview the sync again"
                );
            }
            let version = files.write(&file, previous.as_ref(), &bytes)?;
            next.entries
                .get_mut(&name)
                .context("missing usage entry")?
                .version =
                version.context("usage storage did not return a strong ETag after writing")?;
        }
    }
    if check_listing {
        // A second device may have replaced a file while we were transferring
        // the remaining days. Preserve the last snapshot if the set changed.
        let mut latest = files.list()?.context("shared usage folder disappeared")?;
        latest.retain(|file, _| {
            file.device != id && file.date.is_none_or(|date| (first..=end).contains(&date))
        });
        ensure!(latest == observed, "shared usage changed during transfer");
    }
    let _guard = lock(&folder)?;
    check()?;
    for entry in next.entries.values().filter(|entry| entry.source.is_none()) {
        let path = stage.path().join(&entry.digest);
        if path.try_exists()? {
            fs::rename(path, folder.join(&entry.digest))?;
        }
    }
    transfer.check()?;
    let bytes = next.signed(&publisher)?;
    config::replace_contents(&folder.join(INDEX), &bytes, None)?;
    clean(&folder, &next)?;
    Ok(report)
}

pub(super) fn visit(
    root: &Path,
    first: Date,
    end: Date,
    mut count: impl FnMut(Date, &str, Row),
) -> Result<()> {
    if !root.join(FOLDER).try_exists()? {
        return Ok(());
    }
    let folder = config::private_subdirectories(root, &[FOLDER])?;
    let _guard = lock(&folder)?;
    let index = report_index(root, &folder)?;
    // A served ID replaces any reported candidate. Keep one fixed-size key per
    // distinct request even when several clients report the same operation.
    let mut requests = BTreeMap::<[u8; 32], Option<Box<(Date, String, wire::Call)>>>::new();
    for (name, entry) in index.entries {
        let file = Object::parse(&name).context("invalid usage filename")?;
        let Some(day) = file.date.filter(|date| (first..=end).contains(date)) else {
            continue;
        };
        if entry.source.is_some() {
            continue;
        }
        let plain = cached(&folder, &entry)?;
        for line in plain.split(|&c| c == b'\n').filter(|line| !line.is_empty()) {
            if let Some(id) = line.strip_prefix(b"-") {
                let mut key = [0; 32];
                hex::decode_to_slice(id, &mut key)?;
                requests.insert(key, None);
            } else {
                let mut call: wire::Call = nextjson::from_slice(line)
                    .map_err(|_| anyhow::anyhow!("invalid cached usage record"))?;
                if call.rid.is_empty() {
                    count(day, &file.device, call.into_row());
                    continue;
                }
                // Ordered file names give exact ties to the smaller device ID.
                let mut key = [0; 32];
                hex::decode_to_slice(std::mem::take(&mut call.rid), &mut key)?;
                if requests.get(&key).is_none_or(|old| {
                    old.as_ref()
                        .is_some_and(|entry| call.rank() > entry.2.rank())
                }) {
                    requests.insert(key, Some(Box::new((day, file.device.clone(), call))));
                }
            }
            ensure!(
                requests.len() <= MAX_IDENTIFIERS,
                "too many shared request identifiers"
            );
        }
    }
    for item in requests.into_values().flatten() {
        let (date, id, call) = *item;
        count(date, &id, call.into_row());
    }
    Ok(())
}
