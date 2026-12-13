use super::{MAX_STATE, Plan, Reference, Stale, Suggestions, fixed};
use crate::agents::yaml;
use crate::timestamps;
use crate::{
    config,
    memory::{Entry, KINDS, MAX_FILE, filename, normalized_source, parse, split},
};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value};
use nextjson::{NsonDeserialize, NsonSerialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{ErrorKind, Write},
    path::Path,
    time::SystemTime,
};
use tzcraft::Ticks;

const REVIEW_AGE: i64 = 30 * 24 * 60 * 60;

impl Plan {
    // Keep the model's one-based numbering even when an entry is not part
    // of a proposed change. Reopen only the affected notes under the lock.
    pub(super) fn reviewed(
        entries: Vec<Reference>,
        mut suggestions: Suggestions,
        now: i64,
    ) -> Option<Self> {
        let mut needed = vec![false; entries.len()];
        for (index, entry) in entries.iter().enumerate() {
            if !entry.fixed
                && entry.status == "candidate"
                && timestamps::parse_rfc3339(&entry.updated).is_ok_and(|time| {
                    time.timestamp()
                        .is_ok_and(|seconds| seconds < now.saturating_sub(REVIEW_AGE))
                })
            {
                // Explicit merges and stale reasons take precedence.
                suggestions.stale.push(Stale {
                    id: index + 1,
                    why: "unreviewed".into(),
                });
            }
        }
        for id in suggestions
            .merge
            .iter()
            .flat_map(|merge| merge.ids.iter().copied())
            .chain(suggestions.stale.iter().map(|note| note.id))
        {
            if let Some(index) = id.checked_sub(1).filter(|&i| i < needed.len()) {
                needed[index] = true;
            }
        }
        if !needed.contains(&true) {
            return None;
        }
        let entries = entries
            .into_iter()
            .zip(needed)
            .map(|(entry, keep)| keep.then_some(entry))
            .collect();
        Some(Self {
            entries,
            suggestions,
        })
    }
}

#[derive(PartialEq, NsonDeserialize, NsonSerialize)]
#[njson(rename_all = "snake_case")]
pub(super) enum Phase {
    Applying,
    Applied,
    Undoing,
    Undone,
}

impl Phase {
    pub(super) fn pending(&self) -> bool {
        matches!(self, Self::Applying | Self::Undoing)
    }
}

#[derive(NsonDeserialize, NsonSerialize)]
struct Change {
    id: String,
    before: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    before_modified: Option<String>,
    after: String,
    #[njson(default)]
    applied: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Progress {
    Before,
    After,
    Conflict,
}

impl Change {
    fn writes(&self) -> bool {
        self.before.as_deref() != Some(&self.after)
    }

    fn original_time(&self) -> Result<Option<SystemTime>> {
        let Some(stamp) = &self.before_modified else {
            return Ok(None);
        };
        Ok(Some(
            timestamps::to_system_time(timestamps::parse_rfc3339(stamp)?)
                .context("invalid memory file time in tidy journal")?,
        ))
    }

    // A restart may leave only part of a merge on disk. Compare each note
    // independently, including its original time when that determines its age.
    fn progress(&self, folder: &Path) -> Result<Progress> {
        let current = read(folder, &self.id)?;
        let text = current.as_ref().map(|(raw, _)| raw.as_str());
        if self.writes() && text == Some(&self.after) {
            return Ok(Progress::After);
        }
        if text == self.before.as_deref()
            && self
                .original_time()?
                .is_none_or(|time| current.is_some_and(|(_, modified)| modified == time))
        {
            return Ok(Progress::Before);
        }
        Ok(Progress::Conflict)
    }

    fn apply(&self, folder: &Path) -> Result<bool> {
        if self.progress(folder)? != Progress::Before {
            return Ok(false);
        }
        let path = filename(folder, &self.id)?;
        if self.before.is_some() {
            config::replace_contents(
                &path,
                self.after.as_bytes(),
                Some(fs::metadata(&path)?.permissions()),
            )?;
        } else {
            let mut file = tempfile::NamedTempFile::new_in(folder)?;
            file.write_all(self.after.as_bytes())?;
            file.as_file().sync_all()?;
            file.persist_noclobber(path)?;
        }
        Ok(true)
    }

    fn undo(&self, folder: &Path) -> Result<bool> {
        match self.progress(folder)? {
            Progress::Before => return Ok(true),
            Progress::Conflict => return Ok(false),
            Progress::After => (),
        }
        let path = filename(folder, &self.id)?;
        if let Some(text) = &self.before {
            // Stage contents and the fallback update time together. A crash
            // must not make the restored note appear newly edited.
            config::replace_contents_with_time(
                &path,
                text.as_bytes(),
                Some(fs::metadata(&path)?.permissions()),
                self.original_time()?,
            )?;
        } else {
            fs::remove_file(path)?;
        }
        Ok(true)
    }
}

#[derive(NsonDeserialize, NsonSerialize)]
pub(super) struct Journal {
    pub(super) phase: Phase,
    groups: Vec<Vec<Change>>,
}

impl Journal {
    #[cfg(test)]
    pub(super) fn write_first_change(&self, folder: &Path) -> Result<()> {
        let change = self
            .groups
            .first()
            .and_then(|group| group.first())
            .context("no change")?;
        ensure!(change.apply(folder)?, "change was not written");
        Ok(())
    }

    pub(super) fn plan(
        folder: &Path,
        plans: Vec<Plan>,
        now: i64,
        active: &dyn Fn() -> bool,
    ) -> Result<Self> {
        let updated = timestamps::rfc3339(Ticks::from_unix_seconds(now, 0)?)?;
        let mut groups = Vec::new();
        let mut encoded = 0;
        let mut add = |group: Vec<Change>| -> Result<()> {
            encoded += crate::json::encoded_len(&group).map_err(anyhow::Error::msg)?;
            ensure!(
                encoded <= MAX_STATE,
                "nightly memory tidy journal is too large"
            );
            groups.push(group);
            Ok(())
        };
        for plan in plans {
            let mut available = Vec::with_capacity(plan.entries.len());
            for entry in &plan.entries {
                ensure!(active(), "memory tidy cancelled");
                available.push(match entry {
                    Some(entry) => Note::load(folder, entry)?,
                    None => None,
                });
            }
            for merge in plan.suggestions.merge {
                ensure!(active(), "memory tidy cancelled");
                let ids: BTreeSet<_> = merge.ids.into_iter().collect();
                let Some(members) = ids
                    .iter()
                    .map(|id| note(&available, *id))
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                if members.len() < 2 {
                    continue;
                }
                let protected: Vec<_> = members.iter().filter(|note| fixed(&note.entry)).collect();
                let mut group = Vec::new();
                let target = match protected.as_slice() {
                    [] => {
                        let text = merge.text.trim();
                        if text.is_empty() || text.chars().count() > 2000 {
                            continue;
                        }
                        let kind = if KINDS.contains(&merge.kind.as_str()) {
                            &merge.kind
                        } else {
                            &members[0].entry.kind
                        };
                        let created = merged_note(&members, text, kind, &updated)?;
                        let target = created.id.clone();
                        group.push(created);
                        target
                    }
                    [anchor]
                        if anchor.entry.status == "active"
                            || members.iter().all(|note| note.entry.status == "candidate") =>
                    {
                        group.push(Change {
                            id: anchor.entry.id.clone(),
                            before: Some(anchor.raw.clone()),
                            before_modified: anchor.before_modified.clone(),
                            after: anchor.raw.clone(),
                            applied: false,
                        });
                        anchor.entry.id.clone()
                    }
                    _ => continue,
                };
                for member in members {
                    ensure!(active(), "memory tidy cancelled");
                    if member.entry.id != target {
                        group.push(member.change(
                            "superseded",
                            Some((&target, "merge")),
                            &updated,
                        )?);
                    }
                }
                for id in ids {
                    available[id - 1] = None;
                }
                add(group)?;
            }
            for stale in plan.suggestions.stale {
                ensure!(active(), "memory tidy cancelled");
                if let Some(note) = note(&available, stale.id).filter(|note| !fixed(&note.entry)) {
                    let reason = stale.why.trim().chars().take(300).collect::<String>();
                    add(vec![note.change(
                        "archived",
                        Some(("", &reason)),
                        &updated,
                    )?])?;
                    available[stale.id - 1] = None;
                }
            }
        }
        Ok(Self {
            phase: Phase::Applying,
            groups,
        })
    }

    pub(super) fn apply(&mut self, folder: &Path) -> Result<usize> {
        let mut changed = 0;
        for group in &mut self.groups {
            let progress = group
                .iter()
                .map(|change| change.progress(folder))
                .collect::<Result<Vec<_>>>()?;
            let can_apply = !progress.contains(&Progress::Conflict);
            for (change, current) in group.iter_mut().zip(progress) {
                change.applied = change.writes()
                    && (current == Progress::After || (can_apply && change.apply(folder)?));
                changed += usize::from(change.applied);
            }
        }
        Ok(changed)
    }

    pub(super) fn undo(&self, folder: &Path) -> Result<usize> {
        let mut restored = 0;
        for group in self.groups.iter().rev() {
            let mut originals_restored = true;
            for change in group.iter().rev().filter(|change| change.applied) {
                if change.before.is_none() && !originals_restored {
                    continue;
                }
                if change.undo(folder)? {
                    restored += 1;
                } else {
                    originals_restored = false;
                }
            }
        }
        Ok(restored)
    }
}

fn note(notes: &[Option<Note>], id: usize) -> Option<&Note> {
    notes.get(id.checked_sub(1)?)?.as_ref()
}

struct Note {
    entry: Entry,
    raw: String,
    before_modified: Option<String>,
}

pub(super) fn current(folder: &Path, entry: &Reference) -> Result<Option<String>> {
    Ok(read(folder, &entry.id)?
        .filter(|(_, modified)| entry.file_time.is_none_or(|expected| *modified == expected))
        .map(|(raw, _)| raw)
        .filter(|raw| hex::encode(Sha256::digest(raw.as_bytes())) == entry.revision))
}

impl Note {
    fn load(folder: &Path, reference: &Reference) -> Result<Option<Self>> {
        let Some(raw) = current(folder, reference)? else {
            return Ok(None);
        };
        let normalized = normalized_source(&raw);
        let (front, body) = split(&normalized)?;
        let entry = parse(
            &reference.id,
            front,
            body,
            &reference.updated,
            reference.revision.clone(),
        )?;
        let before_modified = reference.file_time.map(|_| reference.updated.clone());
        Ok(Some(Self {
            entry,
            raw,
            before_modified,
        }))
    }

    fn change(&self, status: &str, link: Option<(&str, &str)>, updated: &str) -> Result<Change> {
        let normalized = normalized_source(&self.raw);
        let (front, body) = split(&normalized)?;
        let mut doc = yaml::configuration(front)?;
        doc.insert("status".into(), (status).into());
        doc.insert("updated".into(), (updated).into());
        if let Some((target, reason)) = link {
            if !target.is_empty() {
                doc.insert("supersededBy".into(), (target).into());
            }
            doc.insert("tidyReason".into(), (reason).into());
        }
        let yaml = yaml::edit(front, &Value::Object(doc))?;
        let mut after = markdown(&self.entry.id, &yaml, body, updated)?;
        if self.raw.contains("\r\n") {
            after = after.replace('\n', "\r\n");
        }
        if self.raw.starts_with('\u{feff}') {
            after.insert(0, '\u{feff}');
        }
        ensure!(
            after.len() <= MAX_FILE,
            "memory file exceeds its size limit"
        );
        Ok(Change {
            id: self.entry.id.clone(),
            before: Some(self.raw.clone()),
            before_modified: self.before_modified.clone(),
            after,
            applied: false,
        })
    }
}

fn read(folder: &Path, id: &str) -> Result<Option<(String, SystemTime)>> {
    let path = filename(folder, id)?;
    let modified = match fs::symlink_metadata(&path) {
        Ok(metadata) => {
            ensure!(metadata.is_file(), "expected a regular memory file");
            metadata.modified()?
        }
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok(Some((
        String::from_utf8(config::read_limited(&path, MAX_FILE)?)?,
        modified,
    )))
}

fn markdown(id: &str, yaml: &str, body: &str, updated: &str) -> Result<String> {
    let front = yaml.trim_end_matches('\n');
    parse(id, front, body, updated, String::new())?;
    let text = format!("---\n{front}\n---\n\n{}\n", body.trim());
    ensure!(text.len() <= MAX_FILE, "memory file exceeds its size limit");
    Ok(text)
}

fn merged_note(members: &[&Note], body: &str, kind: &str, updated: &str) -> Result<Change> {
    let first = members.first().context("merge has no members")?;
    let mut random = [0; 6];
    getrandom::fill(&mut random).map_err(anyhow::Error::msg)?;
    let id = format!("m_{}", hex::encode(random));
    let mut doc = Map::new();
    let status = if members.iter().any(|note| note.entry.status == "active") {
        "active"
    } else {
        "candidate"
    };
    for (key, value) in [
        ("kind", kind),
        ("scope", &first.entry.scope),
        ("status", status),
        ("origin", "inferred"),
        ("updated", updated),
    ] {
        doc.insert(key.into(), (value).into());
    }
    let tags: BTreeSet<_> = members.iter().flat_map(|note| &note.entry.tags).collect();
    doc.insert(
        "tags".into(),
        Value::Array(tags.into_iter().take(64).map(Value::from).collect()),
    );
    let mut created = timestamps::parse_rfc3339(updated)?;
    let fields = ["agent", "session", "dir", "file", "quote", "at"];
    let mut sources = BTreeSet::new();
    let mut ids = Vec::new();
    for note in members {
        ids.push(Value::from(&note.entry.id));
        let raw = normalized_source(&note.raw);
        let (front, _) = split(&raw)?;
        let root = yaml::configuration(front)?;
        let old = root
            .get("created")
            .and_then(Value::as_str)
            .unwrap_or(&note.entry.updated);
        if let Ok(old) = timestamps::parse_rfc3339(old) {
            created = created.min(old);
        }
        for source in root
            .get("sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let values = fields.map(|key| {
                source
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            });
            if values.iter().any(|value| !value.is_empty()) {
                sources.insert(values);
            }
        }
    }
    let mut entries = Vec::new();
    for source in sources.into_iter().take(64) {
        let mut item = Map::new();
        for (key, value) in fields
            .into_iter()
            .zip(source)
            .filter(|(_, value)| !value.is_empty())
        {
            item.insert(key.into(), value.into());
        }
        entries.push(Value::Object(item));
    }
    doc.insert("sources".into(), Value::Array(entries));
    doc.insert("mergedFrom".into(), Value::Array(ids));
    doc.insert("created".into(), (&timestamps::rfc3339(created)?).into());
    if let Some(note) = members.iter().find(|note| !note.entry.why.is_empty()) {
        doc.insert("why".into(), (&note.entry.why).into());
    }
    Ok(Change {
        after: markdown(&id, &yaml::render(&Value::Object(doc))?, body, updated)?,
        id,
        before: None,
        before_modified: None,
        applied: false,
    })
}
