//! Three-way merge of named definitions in a backup's `library` object.
//! The owning library validates and stages downloads before any remote write.
use super::{Bundle, Transfer, named};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

type Entries = BTreeMap<String, Value>;

#[derive(Default)]
pub(crate) struct Local {
    pub entries: Entries,
    pub protected: BTreeSet<String>,
    pub skipped: BTreeSet<String>,
}

pub(crate) trait Schema {
    fn section(&self) -> &'static str;
    fn limit(&self) -> usize;
    fn valid_name(&self, name: &str) -> bool;
    /// Return the portable definition and whether the original row is protected.
    fn decode(&self, row: &Value) -> Result<(Value, bool)>;
    fn encode(&self, name: &str, definition: Value) -> Value;
    fn label(&self, definition: &Value) -> Vec<String>;
}

pub(crate) struct Plan {
    pub downloads: Vec<(String, Option<Value>)>,
    save: bool,
    report: Value,
    upload: Option<Value>,
}

impl Plan {
    /// Validate the entire replacement before uploading. Only hold the local
    /// lock while checking the original revision and replacing the library.
    pub(crate) fn publish<G>(
        self,
        transfer: &Transfer<'_>,
        bundle: Bundle,
        path: &Path,
        contents: impl FnOnce() -> Result<String>,
        revalidate: impl FnOnce() -> Result<G>,
    ) -> Result<Value> {
        let text = self.save.then(contents).transpose()?;
        if !transfer.applying() {
            return Ok(self.report);
        }
        transfer.check()?;
        if let Some(library) = self.upload {
            bundle.upload(transfer, "library", library)?;
        }
        let _guard = revalidate()?;
        transfer.check()?;
        if let Some(text) = text {
            std::fs::create_dir_all(path.parent().context("missing library directory")?)?;
            crate::project_instructions::replace(path, &text)?;
        }
        Ok(self.report)
    }
}

fn changes(schema: &impl Schema, before: &Entries, after: &Entries) -> Vec<Value> {
    named::changed(before, after)
        .into_iter()
        .map(|name| {
            let label = |entry: Option<&Value>| entry.map(|v| schema.label(v));
            json!({"name":name, "before":label(before.get(name)), "after":label(after.get(name))})
        })
        .collect()
}

pub(crate) fn prepare(
    schema: &impl Schema,
    transfer: &Transfer<'_>,
    bundle: &mut Bundle,
    original: &[u8],
    baselines: &mut BTreeMap<String, named::Baseline>,
    local: Local,
) -> Result<Plan> {
    let previous = baselines.remove(&transfer.identity).unwrap_or_default();
    let base = &previous;
    let section = schema.section();
    let mut library = match bundle.sections.remove("library") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map,
        _ => bail!("invalid remote library"),
    };
    let mut rows = match library.remove(section) {
        None | Some(Value::Null) if base.is_empty() => Vec::new(),
        Some(Value::Array(entries)) => entries,
        _ => bail!("missing or invalid remote {section} library"),
    };
    let Local {
        mut entries,
        protected,
        mut skipped,
    } = local;
    if transfer.active.is_some() && transfer.revision.is_none() {
        skipped.extend(entries.keys().filter(|id| !base.contains_key(*id)).cloned());
    }
    skipped.extend(
        entries
            .keys()
            .filter(|id| crate::redaction::contains_sensitive_text(id))
            .cloned(),
    );
    let mut remote = Entries::new();
    let mut retained = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut remaining = schema.limit();
    for row in &rows {
        let id = row
            .get("name")
            .and_then(Value::as_str)
            .context("missing remote definition name")?;
        ensure!(names.insert(id), "duplicate remote {section} name");
        if !schema.valid_name(id) || skipped.contains(id) {
            continue;
        }
        if crate::redaction::contains_sensitive_text(id) {
            skipped.insert(id.to_owned());
            continue;
        }
        let Ok((value, protected)) = schema.decode(row) else {
            skipped.insert(id.to_owned());
            continue;
        };
        remaining = remaining
            .checked_sub(id.len() + crate::json::encoded_len(&value).map_err(anyhow::Error::msg)?)
            .with_context(|| format!("remote {section} library exceeds its size limit"))?;
        if protected {
            retained.insert(id);
        }
        remote.insert(id.to_owned(), value);
    }
    // Incompatible records cannot signal deletion. If either side is in
    // active use, only allow edits flowing away from that side.
    for id in &skipped {
        entries.remove(id);
    }
    let mut merged = named::merge_if(
        &entries,
        &remote,
        base,
        section,
        |id, from_local, from_remote| {
            if from_local && retained.contains(id) || from_remote && protected.contains(id) {
                skipped.insert(id.to_owned());
                return false;
            }
            true
        },
    )?;
    let mut baseline = named::fingerprint(&merged)?;
    for id in &skipped {
        entries.remove(id);
        remote.remove(id);
        if let Some(old) = base.get(id) {
            baseline.insert(id.clone(), old.clone());
        }
    }
    let digest = Sha256::new()
        .chain_update(b"crabforge/library/v1\0")
        .chain_update(section)
        .chain_update(&transfer.identity)
        .chain_update(original);
    let revision = bundle.revision(transfer, digest);
    ensure!(
        transfer.revision.is_none_or(|r| r == revision),
        "{section} library changed, preview the sync again"
    );
    let upload = named::changed(&remote, &merged)
        .into_iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let download = named::changed(&entries, &merged);
    let skipped: Vec<_> = skipped
        .iter()
        .map(|id| crate::redaction::masked_text(id).into_owned())
        .collect();
    let report = json!({
        "revision":revision, "applied":transfer.applying(), "upload":upload,
        "download":download, "skipped":skipped,
        "localChanges":changes(schema, &entries, &merged), "remoteChanges":changes(schema, &remote, &merged)
    });
    let save = !download.is_empty() || baseline != previous;
    if !baseline.is_empty() {
        baselines.insert(transfer.identity.clone(), baseline);
    }
    let downloads = download
        .into_iter()
        .map(|id| (id.clone(), merged.get(id).cloned()))
        .collect();
    let upload = if transfer.applying() && !upload.is_empty() {
        // Keep foreign rows in place and in order. Only a changed definition
        // can be removed, replaced, or added to the end of the array.
        let mut add = upload;
        rows.retain_mut(|row| {
            let id = row
                .get("name")
                .and_then(Value::as_str)
                .expect("validated name");
            if !add.remove(id) {
                return true;
            }
            let Some(value) = merged.remove(id) else {
                return false;
            };
            *row = schema.encode(id, value);
            true
        });
        for id in add {
            if let Some(value) = merged.remove(&id) {
                rows.push(schema.encode(&id, value));
            }
        }
        library.insert(section.into(), Value::Array(rows));
        Some(Value::Object(library))
    } else {
        None
    };
    Ok(Plan {
        downloads,
        save,
        report,
        upload,
    })
}
