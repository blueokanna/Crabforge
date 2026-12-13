use super::{edit_agent, read_agent, sets::compose};
use crate::config::open_import_backup;
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(NsonDeserialize)]
struct Library {
    instructions: Instructions,
    texts: Option<BTreeMap<String, String>>,
    extra: Option<BTreeMap<String, String>>,
    without: Option<Vec<String>>,
}

#[derive(NsonDeserialize)]
struct Instructions {
    agents: Option<Vec<String>>,
    sets: Option<Vec<InstructionSet>>,
    active: Option<String>,
    #[njson(default)]
    each: bool,
    #[njson(rename = "noMemory")]
    no_memory: Option<bool>,
}

#[derive(Default, NsonDeserialize, NsonSerialize)]
struct InstructionSet {
    id: String,
    name: String,
    #[njson(default)]
    on: bool,
    #[njson(default)]
    picked: bool,
    agents: Option<Vec<String>>,
}

impl InstructionSet {
    fn enabled_for(&self, agent: &str) -> bool {
        let agents = self.agents.as_deref().unwrap_or_default();
        self.on && (agents.iter().any(|id| id == agent) || !self.picked && agents.is_empty())
    }
}

struct Selection {
    sets: Vec<InstructionSet>,
    active: String,
    selected: Vec<String>,
    agents: Vec<String>,
    no_memory: bool,
    text: String,
}

impl Library {
    fn select(self, agent: &str, requested: Option<&str>) -> Result<Selection> {
        ensure!(
            !self
                .without
                .is_some_and(|parts| parts.iter().any(|part| part == "instructions")),
            "backup excludes instructions"
        );
        let instructions = self.instructions;
        let mut sets = instructions.sets.unwrap_or_default();
        // Magpie stores the default set implicitly until it has been edited.
        // Other sets retain their library order, including disabled ones.
        let default = match sets.iter().position(|set| set.id == "default") {
            Some(index) => sets.remove(index),
            None => InstructionSet {
                id: "default".into(),
                ..Default::default()
            },
        };
        sets.insert(0, default);
        ensure!(
            sets.len() <= super::sets::MAX_SETS + 1,
            "too many instruction sets in backup"
        );
        let mut ids = BTreeSet::new();
        for set in &sets {
            ensure!(
                !set.id.trim().is_empty() && ids.insert(set.id.as_str()),
                "invalid or duplicate backup instruction set ID"
            );
        }
        let mut texts = self.texts.unwrap_or_default();
        ensure!(
            texts.keys().all(|id| ids.contains(id.as_str())),
            "backup contains text for an unknown instruction set"
        );
        if let Some(id) = requested {
            ensure!(
                ids.contains(id),
                "backup instruction set {id:?} was not found"
            );
        }
        if !instructions.each {
            let active = instructions
                .active
                .as_deref()
                .filter(|id| ids.contains(id))
                .unwrap_or("default");
            for set in &mut sets {
                set.on = set.id == active;
                set.agents = None;
                set.picked = false;
            }
        }
        let active = sets
            .iter()
            .find(|s| s.on)
            .map(|s| s.id.clone())
            .unwrap_or_default();
        // Legacy exports without an assignment field described a shared text.
        // An explicit list, even an empty one, always limits the recipients.
        let enabled = instructions
            .agents
            .as_ref()
            .map_or(!instructions.each, |ids| ids.iter().any(|id| id == agent));
        let agents = instructions.agents.unwrap_or_default();
        let selected: Vec<_> = sets
            .iter()
            .filter(|s| requested.map_or_else(|| enabled && s.enabled_for(agent), |id| id == s.id))
            .map(|s| s.id.clone())
            .collect();
        let extra = self
            .extra
            .unwrap_or_default()
            .remove(agent)
            .filter(|_| enabled || requested.is_some());
        let text = compose(
            selected
                .iter()
                .filter_map(|id| texts.remove(id))
                .chain(extra),
        )?;
        Ok(Selection {
            sets,
            active,
            selected,
            agents,
            no_memory: instructions.no_memory.unwrap_or_default(),
            text,
        })
    }
}

pub struct BackupInstructions<'a> {
    pub agent: &'a str,
    pub set: Option<&'a str>,
    pub revision: Option<&'a str>,
    pub apply: bool,
}

#[derive(NsonSerialize)]
pub struct ImportReport {
    sets: Vec<InstructionSet>,
    active_set: String,
    selected_set: String,
    selected_sets: Vec<String>,
    source_agents: Vec<String>,
    source_no_memory: bool,
    agent: String,
    path: String,
    revision: String,
    text: String,
    action: &'static str,
    applied: bool,
}

/// Compose the enabled sets and the selected agent's additions without opening
/// source files named by another computer or publishing a memory digest.
pub fn import_backup(
    dir: &Path,
    file: &Path,
    passphrase: &str,
    options: BackupInstructions<'_>,
) -> Result<ImportReport> {
    let BackupInstructions {
        agent,
        set,
        revision,
        apply,
    } = options;
    let mut backup = open_import_backup(file, passphrase)?;
    let library: Library = nextjson::from_value(
        backup
            .remove("library")
            .filter(|value| !value.is_null())
            .context("encrypted backup has no library section")?,
    )
    .map_err(|_| anyhow::anyhow!("invalid backup instruction sets"))?;
    let Selection {
        sets,
        active,
        selected,
        agents,
        no_memory,
        text,
    } = library.select(agent, set)?;

    let mut current = read_agent(dir, agent)?;
    if let Some(expected) = revision {
        ensure!(
            expected == current.revision,
            "instructions changed; reload the file"
        );
    }
    let action = if text.is_empty() {
        "unassigned"
    } else if current.text == text {
        "identical"
    } else if current.text.is_empty() {
        "create"
    } else if revision.is_some() {
        "replace"
    } else {
        "conflict"
    };
    if apply && !matches!(action, "identical" | "unassigned") {
        ensure!(
            action != "conflict",
            "managed instructions already exist; review the preview revision before replacing them"
        );
        edit_agent(dir, agent, &current.revision, Some(&text))?;
        current = read_agent(dir, agent)?;
    }
    Ok(ImportReport {
        sets,
        active_set: active,
        selected_set: selected.first().cloned().unwrap_or_default(),
        selected_sets: selected,
        source_agents: agents,
        source_no_memory: no_memory,
        agent: agent.into(),
        path: current.path,
        revision: current.revision,
        text,
        action,
        applied: apply && action != "unassigned",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_instructions::MAX_DOCUMENT;
    use nextjson::{Value, json};

    fn selection(library: Value, agent: &str, id: Option<&str>) -> Result<Selection> {
        nextjson::from_value::<Library>(library)
            .map_err(anyhow::Error::msg)?
            .select(agent, id)
    }

    #[test]
    fn each_composes_default_then_library_order_then_only_the_requested_agents_extra() -> Result<()>
    {
        let library = json!({
            "instructions":{"agents":["agy","claude"], "each":true, "active":"private", "noMemory":true,
                "sets":[
                    {"id":"z","name":"First","on":true,"agents":["agy"]},
                    {"id":"private","name":"Claude only","on":true,"agents":["claude"],"picked":true},
                    {"id":"empty","name":"Nobody","on":true,"agents":[],"picked":true},
                    {"id":"default","name":"","on":true},
                    {"id":"a","name":"Second","on":true},
                    {"id":"off","name":"Off"}
                ]},
            "texts":{"z":"First\r\nline", "a":"Second", "default":"\u{feff}Default\n", "private":"Private", "empty":"Skip", "off":"Disabled"},
            "extra":{"agy":"Extra", "codex":"Not enabled"}
        });
        let agy = selection(library.clone(), "agy", None)?;
        assert_eq!(agy.active, "default");
        assert!(agy.no_memory);
        assert_eq!(agy.selected, ["default", "z", "a"]);
        assert_eq!(agy.text, "Default\n\nFirst\nline\n\nSecond\n\nExtra");
        assert_eq!(
            selection(library.clone(), "claude", None)?.text,
            "Default\n\nPrivate\n\nSecond"
        );
        assert!(selection(library.clone(), "codex", None)?.text.is_empty());
        assert_eq!(
            selection(library, "agy", Some("off"))?.text,
            "Disabled\n\nExtra"
        );
        Ok(())
    }

    #[test]
    fn legacy_active_selection_and_combined_document_limits() -> Result<()> {
        let set = json!({"id":"rust","name":"Rust"});
        let legacy = json!({"instructions":{"active":"rust","sets":[set]},"texts":{"rust":"Test","default":"Fallback"}});
        assert_eq!(selection(legacy.clone(), "codex", None)?.text, "Test");
        let excluded = json!({"instructions":{"agents":["claude"]},"texts":{"default":"Private"},"extra":{"agy":"Local"}});
        assert!(selection(excluded, "agy", None)?.text.is_empty());
        assert!(
            selection(
                json!({"instructions":{},"without":["instructions"]}),
                "agy",
                None
            )
            .is_err()
        );
        assert!(selection(legacy, "codex", Some("missing")).is_err());
        assert!(selection(json!({"instructions":{"sets":[set,set]}}), "agy", None).is_err());
        assert!(
            selection(
                json!({"instructions":{},"texts":{"unknown":"test"}}),
                "agy",
                None
            )
            .is_err()
        );
        assert!(selection(json!({"instructions":{},"texts":{"default":"A".repeat(MAX_DOCUMENT as usize)},"extra":{"agy":"B"}}),"agy",None).is_err());
        assert!(
            selection(
                json!({"instructions":{},"extra":{"agy":super::super::AGENT_MEMORY_BEGIN}}),
                "agy",
                None
            )
            .is_err()
        );
        Ok(())
    }
}
