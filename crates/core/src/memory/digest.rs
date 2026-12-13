use super::{Entry, KINDS, project_key, scan_while, scope_key};
use anyhow::{Result, ensure};
use std::{cmp::Reverse, collections::BTreeMap, path::Path};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const PROJECT_INTRO: &str =
    "## Project memory\n\nUse these notes with the project's instructions.\n";
const GLOBAL_INTRO: &str =
    "## Memory\n\nUse these notes alongside the user's current request and project instructions.\n";
const AGENT_INTRO: &str =
    "## Agent memory\n\nUse these notes with the user's current instructions.\n";
const HEADINGS: [&str; 7] = [
    "About the user",
    "Preferences",
    "Rules",
    "References",
    "Facts",
    "Procedures",
    "Recent decisions",
];

pub fn project_digest(dir: &Path, project: &Path) -> Result<String> {
    let scope = format!("project:{}", project_key(project)?);
    scope_digest(dir, &scope, Digest::new(PROJECT_INTRO, 1500))
}

fn scope_digest(dir: &Path, scope: &str, mut digest: Digest) -> Result<String> {
    active_entries(dir, None, |entry| {
        if entry.scope == scope {
            digest.push(entry);
        }
    })?;
    Ok(digest.render())
}

/// Preview global notes and, when selected, the specified agent's own notes.
pub fn agent_digest(dir: &Path, agent: Option<&str>) -> Result<String> {
    let Some(agent) = agent else {
        return scope_digest(dir, "global", Digest::new(GLOBAL_INTRO, 4000));
    };
    let mut digests = agent_digests(dir, [agent], None)?;
    Ok(digests.remove(agent).expect("requested agent"))
}

// Read one consistent set of notes for every target due on this tick. Only
// global entries are shared. Agent notes have separate character budgets.
pub(crate) fn agent_digests<'a>(
    dir: &Path,
    agents: impl IntoIterator<Item = &'a str>,
    active: Option<&dyn Fn() -> bool>,
) -> Result<BTreeMap<&'a str, String>> {
    let mut global = Digest::new(GLOBAL_INTRO, 4000);
    let mut targets = BTreeMap::new();
    for agent in agents {
        targets.insert(
            scope_key("agent", agent)?,
            (agent, Digest::new(AGENT_INTRO, 1000)),
        );
    }
    active_entries(dir, active, |entry| {
        if entry.scope == "global" {
            global.push(entry);
        } else if let Some((_, notes)) = targets.get_mut(&entry.scope) {
            notes.push(entry);
        }
    })?;
    let global = global.render();
    let mut result = BTreeMap::new();
    for (agent, notes) in targets.into_values() {
        let mut digest = global.clone();
        let specific = notes.render();
        if !digest.is_empty() && !specific.is_empty() {
            digest.push('\n');
        }
        digest.push_str(&specific);
        result.insert(agent, digest);
    }
    Ok(result)
}

fn active_entries(
    dir: &Path,
    active: Option<&dyn Fn() -> bool>,
    mut visit: impl FnMut(Entry),
) -> Result<()> {
    let mut unreadable = scan_while(&dir.join("memory"), active, |entry| {
        if entry.status == "active" {
            visit(entry);
        }
    })?;
    unreadable.sort_unstable();
    ensure!(
        unreadable.is_empty(),
        "cannot build a digest while memory files are unreadable: {}",
        unreadable.join(", ")
    );
    Ok(())
}

struct Note {
    rank: (
        Reverse<bool>,
        usize,
        Reverse<Option<OffsetDateTime>>,
        String,
    ),
    line: String,
    cost: usize,
}

impl From<Entry> for Note {
    fn from(entry: Entry) -> Self {
        let kind = KINDS.iter().position(|kind| *kind == entry.kind).unwrap();
        let updated = OffsetDateTime::parse(&entry.updated, &Rfc3339).ok();
        let mut lines = entry.text.lines().map(str::trim_end);
        let mut line = String::with_capacity(entry.text.len() + entry.why.len() + 16);
        line.push_str("- ");
        line.push_str(lines.next().unwrap_or_default());
        for content in lines {
            line.push('\n');
            if !content.is_empty() {
                line.push_str("  ");
                line.push_str(content);
            }
        }
        if !entry.why.is_empty() {
            line.push_str(" (reason:");
            for word in entry.why.split_whitespace() {
                line.push(' ');
                line.push_str(word);
            }
            line.push(')');
        }
        if line.contains("<!-- crabforge:") {
            line = line.replace("<!-- crabforge:", "<!-- crabforge :");
        }
        line.push('\n');
        Self {
            rank: (Reverse(entry.pinned), kind, Reverse(updated), entry.id),
            cost: line.chars().count(),
            line,
        }
    }
}

struct Digest {
    intro: &'static str,
    available: usize,
    notes: Vec<Note>,
    next_prune: usize,
}

impl Digest {
    fn new(intro: &'static str, budget: usize) -> Self {
        Self {
            intro,
            available: budget - intro.chars().count(),
            notes: Vec::new(),
            next_prune: 128,
        }
    }

    fn push(&mut self, entry: Entry) {
        let note = Note::from(entry);
        if note.cost > self.available {
            return;
        }
        self.notes.push(note);
        if self.notes.len() < self.next_prune {
            return;
        }
        // Future higher-ranked notes can displace a long note and make a
        // shorter one fit. Keep an upper bound for each section, with its
        // heading already paid. Each earlier line either consumes its cost
        // or was skipped with strictly less space left than its cost.
        let mut room =
            HEADINGS.map(|heading| self.available.saturating_sub(heading.chars().count() + 6));
        self.notes.sort_unstable_by(|a, b| a.rank.cmp(&b.rank));
        self.notes.retain(|note| {
            let left = &mut room[note.rank.1];
            if note.cost > *left {
                return false;
            }
            *left = (*left - note.cost).max(note.cost - 1);
            true
        });
        self.next_prune = 128.max(2 * self.notes.len());
    }

    fn render(mut self) -> String {
        self.notes.sort_unstable_by(|a, b| a.rank.cmp(&b.rank));
        let mut groups: [String; HEADINGS.len()] = Default::default();
        for note in self.notes {
            if self.available < 4 {
                break;
            }
            let kind = note.rank.1;
            let section = &mut groups[kind];
            let heading = HEADINGS[kind];
            let cost = note.cost
                + if section.is_empty() {
                    heading.chars().count() + 6
                } else {
                    0
                };
            if cost > self.available {
                continue;
            }
            if section.is_empty() {
                section.push_str(&format!("\n### {heading}\n"));
            }
            section.push_str(&note.line);
            self.available -= cost;
        }
        if groups.iter().all(String::is_empty) {
            return String::new();
        }
        format!("{}{}", self.intro, groups.concat())
    }
}

#[test]
fn later_pins_can_displace_long_notes_and_make_room_for_shorter_ones() -> Result<()> {
    let note = |id: usize, text: &str, pinned: bool| -> Result<Entry> {
        let mut entry = super::parse(&format!("n{id:04}"), "", text, "", String::new())?;
        entry.pinned = pinned;
        Ok(entry)
    };
    let mut digest = Digest::new("", 100);
    digest.push(note(0, &"长".repeat(82), false)?);
    digest.push(note(1, "short", false)?);
    for i in 2..128 {
        digest.push(note(i, &"长".repeat(82), false)?);
    }
    digest.push(note(128, "pinned", true)?);
    assert_eq!(digest.render(), "\n### Facts\n- pinned\n- short\n");

    // Compare against keeping every line, including late-arriving higher
    // priorities, ties, multiple headings, multiline text and escaped markers.
    for (intro, limit) in [
        (GLOBAL_INTRO, 4000),
        (PROJECT_INTRO, 1500),
        (AGENT_INTRO, 1000),
    ] {
        let mut all = Digest::new(intro, limit);
        let mut bounded = Digest::new(intro, limit);
        for n in 0..2048 {
            let i = (n * 1493) % 2048;
            let text = format!(
                "{i} {}\n  <!-- crabforge:marker -->",
                "文".repeat(i * 79 % 509)
            );
            let make = || -> Result<Entry> {
                let mut entry = note(i, &text, i % 17 == 0)?;
                entry.kind = KINDS[i % KINDS.len()].into();
                entry.updated = format!("2026-10-{:02}T12:30:00Z", 1 + i % 25);
                entry.why = "quoted\n reason".into();
                Ok(entry)
            };
            all.notes.push(Note::from(make()?));
            bounded.push(make()?);
        }
        let output = bounded.render();
        assert!(!output.is_empty() && output.chars().count() <= limit);
        assert!(output.contains("<!-- crabforge :marker --> (reason: quoted reason)"));
        assert_eq!(output, all.render());
    }
    Ok(())
}
