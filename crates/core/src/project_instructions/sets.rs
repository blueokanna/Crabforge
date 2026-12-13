//! Reusable instruction text. Saving a definition never writes to a native profile.
use super::{
    MAX_DOCUMENT, Section, agent_target, instruction_owner, library_lock, replace, updated,
    write_locked,
};
use crate::{backup_sync::named, config};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub(crate) mod sync;

const MAX_LIBRARY: usize = 4 * 1024 * 1024;
pub(super) const MAX_SETS: usize = 1024;
const TARGETS: [&str; 3] = ["agy", "claude", "codex"];
const DEFAULT: &str = "default";

#[derive(NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct Set {
    pub id: String,
    pub name: String,
    pub text: String,
    pub on: bool,
    pub agents: Vec<String>,
}

#[derive(Default, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
struct Store {
    sets: Vec<Set>,
    #[njson(default)]
    extra: BTreeMap<String, String>,
    #[njson(default)]
    baselines: BTreeMap<String, named::Baseline>,
}

pub enum Edit {
    Save(Set),
    Remove(String),
    Move { id: String, up: bool },
    Extra { agent: String, text: String },
}

fn path(dir: &Path) -> PathBuf {
    dir.join("project-instructions/sets.json")
}

fn target(agent: &str) -> Result<&str> {
    let agent = instruction_owner(agent);
    ensure!(TARGETS.contains(&agent), "unknown instruction recipient");
    Ok(agent)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn valid_name(name: &str) -> bool {
    name.chars().count() <= 128
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

pub(super) fn compose(parts: impl IntoIterator<Item = impl AsRef<str>>) -> Result<String> {
    let mut text = String::new();
    for part in parts {
        let part = part.as_ref().trim_start_matches('\u{feff}').trim();
        if part.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        ensure!(
            (text.len() + part.len()) as u64 <= MAX_DOCUMENT && !part.contains('\0'),
            "invalid or oversized instructions"
        );
        text.push_str(&part.replace("\r\n", "\n"));
    }
    ensure!(
        updated("", &text, Section::Instructions)?.len() as u64 <= MAX_DOCUMENT,
        "composed instructions exceed the file size limit"
    );
    Ok(text)
}

impl Store {
    fn load(path: &Path) -> Result<Self> {
        match path.symlink_metadata() {
            Ok(metadata) => ensure!(
                metadata.is_file() && !crate::skills::tree::is_link(&metadata),
                "expected a regular instruction library file"
            ),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.into()),
        }
        let bytes = config::read_limited(path, MAX_LIBRARY)?;
        let value = crate::json::unique_object_with_limit(&bytes, 128 * 1024)
            .context("ambiguous or invalid instruction library")?;
        drop(bytes);
        let store: Self = nextjson::from_value(value).map_err(anyhow::Error::msg)?;
        store.validate()?;
        Ok(store)
    }

    fn validate(&self) -> Result<()> {
        let mut seen = BTreeSet::new();
        ensure!(self.sets.len() <= MAX_SETS, "too many instruction sets");
        for (index, set) in self.sets.iter().enumerate() {
            ensure!(
                valid_id(&set.id) && seen.insert(&set.id) && (index == 0 || set.id != DEFAULT),
                "invalid or duplicate instruction set ID"
            );
            ensure!(valid_name(&set.name), "invalid instruction set name");
            ensure!(
                set.agents.iter().all(|id| TARGETS.contains(&id.as_str()))
                    && set.agents.windows(2).all(|pair| pair[0] < pair[1]),
                "invalid instruction recipients"
            );
            compose([&set.text])?;
        }
        for (agent, extra) in &self.extra {
            ensure!(
                TARGETS.contains(&agent.as_str()),
                "unknown instruction recipient"
            );
            compose([extra])?;
        }
        for agent in TARGETS {
            self.preview(agent)?;
        }
        Ok(())
    }

    fn contents(&self) -> Result<String> {
        self.validate()?;
        let text = nextjson::to_string(self).map_err(anyhow::Error::msg)?;
        ensure!(
            text.len() <= MAX_LIBRARY,
            "instruction library exceeds 4 MiB"
        );
        Ok(text)
    }

    // Saved destinations may advance without invalidating an open editor.
    fn revision(&self) -> Result<String> {
        let bytes = nextjson::to_vec(&(&self.sets, &self.extra)).map_err(anyhow::Error::msg)?;
        Ok(hex::encode(Sha256::digest(bytes)))
    }

    fn preview(&self, agent: &str) -> Result<String> {
        let agent = target(agent)?;
        compose(
            self.sets
                .iter()
                .filter(|s| s.on && s.agents.iter().any(|a| a == agent))
                .map(|s| &s.text)
                .chain(self.extra.get(agent)),
        )
    }

    fn index(&self, id: &str) -> Result<usize> {
        self.sets
            .iter()
            .position(|s| s.id == id)
            .context("instruction set not found")
    }

    fn edit(&mut self, change: Edit) -> Result<()> {
        match change {
            Edit::Save(mut set) => {
                set.name = set.name.trim().into();
                ensure!(
                    set.id == DEFAULT || !set.name.is_empty(),
                    "enter an instruction set name"
                );
                set.text = compose([&set.text])?;
                for agent in &mut set.agents {
                    *agent = target(agent)?.into();
                }
                set.agents.sort();
                set.agents.dedup();
                if let Ok(index) = self.index(&set.id) {
                    self.sets[index] = set;
                } else if set.id == DEFAULT {
                    self.sets.insert(0, set);
                } else {
                    self.sets.push(set);
                }
            }
            Edit::Remove(id) => {
                ensure!(
                    id != DEFAULT,
                    "the default instruction set can be emptied or disabled"
                );
                let index = self.index(&id)?;
                self.sets.remove(index);
            }
            Edit::Move { id, up } => {
                let i = self.index(&id)?;
                let next = if up {
                    i.checked_sub(1).context("already first")?
                } else {
                    i + 1
                };
                ensure!(
                    next < self.sets.len() && id != DEFAULT && self.sets[next].id != DEFAULT,
                    "invalid instruction set position"
                );
                self.sets.swap(i, next);
            }
            Edit::Extra { agent, text } => {
                let id = target(&agent)?;
                let text = compose([text])?;
                if text.is_empty() {
                    self.extra.remove(id);
                } else {
                    self.extra.insert(id.into(), text);
                }
            }
        }
        Ok(())
    }
}

#[derive(NsonSerialize)]
struct View<'a> {
    sets: &'a [Set],
    extra: &'a BTreeMap<String, String>,
    revision: String,
}

pub fn library(dir: &Path, change: Option<(Edit, &str)>) -> Result<String> {
    let _guard = library_lock(dir, None)?;
    let path = path(dir);
    let mut store = Store::load(&path)?;
    if let Some((change, expected)) = change {
        ensure!(
            store.revision()? == expected,
            "instruction sets changed, reload the library"
        );
        store.edit(change)?;
        replace(&path, &store.contents()?)?;
    }
    nextjson::to_string(&View {
        sets: &store.sets,
        extra: &store.extra,
        revision: store.revision()?,
    })
    .map_err(anyhow::Error::msg)
}

/// A preview binds both revisions. An empty selection cannot remove an existing
/// block. Explicit removal is available in the user instructions editor.
pub fn preview(dir: &Path, agent: &str, expected: Option<&str>) -> Result<nextjson::Value> {
    let _guard = library_lock(dir, None)?;
    let store = Store::load(&path(dir))?;
    let text = store.preview(agent)?;
    let current = super::read_agent(dir, agent)?;
    let revision = hex::encode(
        Sha256::new()
            .chain_update(store.revision()?)
            .chain_update(&current.revision)
            .chain_update(target(agent)?)
            .finalize(),
    );
    if let Some(expected) = expected {
        ensure!(
            revision == expected,
            "instruction sets or user file changed, preview again"
        );
        ensure!(!text.is_empty(), "no instructions selected for this client");
        write_locked(
            dir,
            || agent_target(agent),
            &current.revision,
            Some(&text),
            Section::Instructions,
        )?;
    }
    Ok(
        nextjson::json!({"agent":target(agent)?,"path":current.path,"text":text,"revision":revision,"applied":expected.is_some()}),
    )
}
