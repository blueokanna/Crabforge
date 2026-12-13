//! Display groups are ordered. A skill belongs to at most one group, independent
//! of its source, snapshot and assignments to native clients.
use super::{Store, encode, validate_name};
use crate::{
    backup_sync::{library, named},
    redaction::contains_sensitive_bytes,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, NsonDeserialize, NsonSerialize, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub(super) struct Group {
    pub name: String,
    pub skills: Vec<String>,
}

pub enum GroupEdit {
    /// Move members into a new or existing group. A rename preserves its position.
    Add {
        name: String,
        old: Option<String>,
        skills: Vec<String>,
    },
    /// Replace the selection shown in the editor, including any deselections.
    Set {
        name: String,
        old: Option<String>,
        skills: Vec<String>,
    },
    /// An empty selection removes only the grouping, leaving all files intact.
    Remove { name: String, skills: Vec<String> },
}

pub(super) fn validate(groups: &[Group]) -> Result<()> {
    let mut names = BTreeSet::new();
    let mut members = BTreeSet::new();
    for group in groups {
        let name = &group.name;
        ensure!(
            !name.is_empty()
                && name.trim() == name
                && name.chars().count() <= 128
                && !name.chars().any(|c| c.is_control()
                    || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
                && names.insert(name),
            "invalid or duplicate skill group name"
        );
        ensure!(!group.skills.is_empty(), "select at least one skill");
        for skill in &group.skills {
            validate_name(skill)?;
            ensure!(members.insert(skill), "skill belongs to multiple groups");
        }
    }
    Ok(())
}

impl Store {
    pub(super) fn group_revision(&self) -> Result<String> {
        let names: Vec<_> = self.skills.keys().collect();
        Ok(hex::encode(Sha256::digest(encode(&(&self.groups, names))?)))
    }

    pub(super) fn prune_groups(&mut self) {
        self.groups.retain_mut(|group| {
            group.skills.retain(|name| self.skills.contains_key(name));
            !group.skills.is_empty()
        });
    }

    pub(super) fn edit_group(&mut self, edit: GroupEdit, expected: Option<&str>) -> Result<()> {
        if let Some(expected) = expected {
            ensure!(
                self.group_revision()? == expected,
                "skill groups changed, reload the library"
            );
        }
        let replace = matches!(edit, GroupEdit::Set { .. });
        match edit {
            GroupEdit::Remove { name, skills } => {
                let group = self
                    .groups
                    .iter_mut()
                    .find(|g| g.name == name.trim())
                    .context("skill group not found")?;
                let remove: BTreeSet<_> = skills.into_iter().collect();
                group
                    .skills
                    .retain(|id| !remove.is_empty() && !remove.contains(id));
            }
            GroupEdit::Add { name, old, skills } | GroupEdit::Set { name, old, skills } => {
                let name = name.trim();
                let old = old.as_deref().map(str::trim);
                ensure!(!name.is_empty(), "enter a skill group name");
                ensure!(
                    !skills.is_empty() || old.is_some() && !replace,
                    "select at least one skill"
                );
                let destination = self.groups.iter().position(|g| g.name == name);
                let index = if let Some(old) = old {
                    ensure!(
                        old == name || destination.is_none(),
                        "skill group already exists"
                    );
                    self.groups
                        .iter()
                        .position(|g| g.name == old)
                        .context("skill group not found")?
                } else if let Some(index) = destination {
                    ensure!(!replace, "skill group already exists");
                    index
                } else {
                    self.groups.len()
                };
                let mut selected = BTreeSet::new();
                let mut members = self
                    .groups
                    .get(index)
                    .map(|g| g.skills.clone())
                    .unwrap_or_default();
                let existing: BTreeSet<_> = members.iter().cloned().collect();
                for id in skills {
                    ensure!(self.skills.contains_key(&id), "skill not found");
                    if selected.insert(id.clone()) && !existing.contains(&id) {
                        members.push(id);
                    }
                }
                if replace {
                    members.retain(|id| selected.contains(id));
                }
                for group in &mut self.groups {
                    group.skills.retain(|id| !selected.contains(id));
                }
                let group = Group {
                    name: name.into(),
                    skills: members,
                };
                if index == self.groups.len() {
                    self.groups.push(group);
                } else {
                    self.groups[index] = group;
                }
            }
        }
        self.prune_groups();
        validate(&self.groups)
    }
}

#[derive(Default)]
pub(super) struct Sync {
    pub local: Vec<Group>,
    pub base: named::Baseline,
}

fn order(names: &[&str]) -> Result<String> {
    Ok(hex::encode(Sha256::digest(encode(&names)?)))
}

fn known_names<'a>(groups: &'a [Group], base: &named::Baseline) -> Vec<&'a str> {
    groups
        .iter()
        .filter(|g| base.contains_key(&g.name))
        .map(|g| g.name.as_str())
        .collect()
}

// Ignore new names when checking whether the other device reordered existing
// groups. A deletion can hide the previous order, so require agreement on the
// surviving names if neither side can establish the old order.
fn local_order_first(local: &[Group], remote: &[Group], base: &named::Baseline) -> Result<bool> {
    let Some(previous) = base.get("") else {
        return Ok(false);
    };
    let left = known_names(local, base);
    let right = known_names(remote, base);
    if left == right {
        return Ok(right.len() == remote.len());
    }
    let unchanged = |names: &[&str]| -> Result<bool> {
        Ok(names.len() + 1 == base.len() && order(names)? == *previous)
    };
    if unchanged(&right)? {
        return Ok(true);
    }
    if !unchanged(&left)? {
        let a = left.iter().copied().collect::<BTreeSet<_>>();
        let b = right.iter().copied().collect::<BTreeSet<_>>();
        ensure!(
            left.iter()
                .filter(|name| b.contains(**name))
                .eq(right.iter().filter(|name| a.contains(**name))),
            "both copies changed skill group order"
        );
    }
    Ok(false)
}

fn indexed(groups: &[Group]) -> BTreeMap<String, Vec<String>> {
    groups
        .iter()
        .map(|g| (g.name.clone(), g.skills.clone()))
        .collect()
}

fn skipped() -> library::Related {
    library::Related {
        report: Some(("skillGroups", json!({"skipped":true}))),
        ..Default::default()
    }
}

fn changes(before: &[Group], after: &[Group]) -> Vec<Value> {
    let rows = |groups: &[Group]| {
        groups
            .iter()
            .enumerate()
            .map(|(pos, g)| {
                // Include positions so that a reorder is visible in a preview too.
                let labels = g
                    .skills
                    .iter()
                    .enumerate()
                    .map(|(index, id)| format!("{}.{} {id}", pos + 1, index + 1))
                    .collect::<Vec<_>>();
                (g.name.clone(), labels)
            })
            .collect::<BTreeMap<_, _>>()
    };
    let (old, new) = (rows(before), rows(after));
    after
        .iter()
        .chain(before.iter().filter(|g| !new.contains_key(&g.name)))
        .map(|g| &g.name)
        .filter(|id| old.get(*id) != new.get(*id))
        .map(|id| json!({"name":id,"before":old.get(id),"after":new.get(id)}))
        .collect()
}

impl Sync {
    /// A group spanning two libraries is indivisible. Keep the layout on each
    /// side when a member is unavailable, even if other folders can still sync.
    pub(super) fn merge(
        &mut self,
        library: &mut Map,
        agreed: &library::Entries,
        removed: &BTreeSet<&String>,
        scheduled: bool,
    ) -> Result<library::Related> {
        let remote = match library.get("skillGroups").filter(|v| !v.is_null()) {
            None if !self.base.is_empty() => return Ok(skipped()),
            None if self.local.is_empty() => return Ok(library::Related::default()),
            None => Vec::new(),
            Some(value) => {
                if crate::json::encoded_len(value).map_err(anyhow::Error::msg)? > super::MAX_LIBRARY
                {
                    return Ok(skipped());
                }
                let Ok(groups) = nextjson::from_value::<Vec<Group>>(value.clone()) else {
                    return Ok(skipped());
                };
                if validate(&groups).is_err() {
                    return Ok(skipped());
                }
                groups
            }
        };
        if self.local.iter().chain(&remote).any(|group| {
            contains_sensitive_bytes(group.name.as_bytes())
                || group
                    .skills
                    .iter()
                    .any(|id| !agreed.contains_key(id) && !removed.contains(id))
        }) || scheduled && self.local.iter().any(|g| !self.base.contains_key(&g.name))
        {
            return Ok(skipped());
        }
        let mut members = named::merge(
            &indexed(&self.local),
            &indexed(&remote),
            &self.base,
            "skill group",
        )?;
        // Empty names are invalid, so this key can hold the order fingerprint
        // without colliding with a user group. Keep the side that reordered
        // the list. Concurrent additions follow the existing remote order.
        let (first, second) = if local_order_first(&self.local, &remote, &self.base)? {
            (&self.local, &remote)
        } else {
            (&remote, &self.local)
        };
        let mut merged = Vec::new();
        for group in first.iter().chain(second) {
            if let Some(mut skills) = members.remove(&group.name) {
                skills.retain(|id| agreed.contains_key(id));
                if !skills.is_empty() {
                    merged.push(Group {
                        name: group.name.clone(),
                        skills,
                    });
                }
            }
        }
        // Detect simultaneous moves to two different groups before any write.
        validate(&merged)?;
        let mut baseline = named::fingerprint(&indexed(&merged))?;
        if !merged.is_empty() {
            baseline.insert(String::new(), order(&known_names(&merged, &baseline))?);
        }
        let upload = merged != remote;
        let download = merged != self.local;
        let save = download || self.base != baseline;
        self.base = baseline;
        let report = if download || upload {
            Some((
                "skillGroups",
                json!({
                    "localChanges":changes(&self.local,&merged),
                    "remoteChanges":changes(&remote,&merged)
                }),
            ))
        } else {
            None
        };
        if upload {
            library.insert("skillGroups".into(), json!(merged));
        }
        self.local = merged;
        Ok(library::Related {
            save,
            upload,
            report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, ids: &[&str]) -> Group {
        Group {
            name: name.into(),
            skills: ids.iter().map(|s| (*s).into()).collect(),
        }
    }

    fn agree(sync: &mut Sync, remote: &[Group]) -> Result<library::Related> {
        let mut map = Map::new();
        map.insert("skillGroups".into(), json!(remote));
        let skills = ["alpha", "beta", "gamma", "delta"]
            .into_iter()
            .map(|id| (id.to_owned(), Value::Null))
            .collect();
        sync.merge(&mut map, &skills, &BTreeSet::new(), false)
    }

    #[test]
    fn conflicting_moves_and_order_changes_leave_both_versions_available() -> Result<()> {
        let a = group("A", &["alpha"]);
        let b = group("B", &["beta"]);
        let c = group("C", &["gamma"]);
        let mut sync = Sync::default();
        agree(&mut sync, &[a.clone(), b.clone(), c.clone()])?;
        let previous = sync.base.clone();
        sync.local.swap(1, 2);
        let mut remote = vec![b.clone(), a.clone(), c.clone()];
        assert!(agree(&mut sync, &remote).is_err());
        assert_eq!(sync.base, previous);
        assert_eq!(sync.local, [a.clone(), c.clone(), b.clone()]);
        remote.swap(0, 1);
        sync.local[0].skills.push("delta".into());
        remote[1].skills.push("delta".into());
        assert!(agree(&mut sync, &remote).is_err());
        assert_eq!(sync.base, previous);
        sync.local[0].skills.pop();
        remote[1].skills.pop();
        let d = group("D", &["delta"]);
        remote.push(d.clone());
        let changes = agree(&mut sync, &remote)?.report.unwrap().1;
        assert_eq!(changes["remoteChanges"][0]["name"], json!("C"));
        assert_eq!(changes["remoteChanges"][0]["after"], json!(["2.1 gamma"]));
        assert_eq!(changes["localChanges"][0]["name"], json!("D"));
        assert_eq!(sync.local, [a, c, b, d]);
        let converged = sync.local.clone();
        let plan = agree(&mut sync, &converged)?;
        assert!(!plan.save && !plan.upload && plan.report.is_none());
        Ok(())
    }

    #[test]
    fn omitted_layout_and_unavailable_members_preserve_the_destination_baseline() -> Result<()> {
        let mut sync = Sync::default();
        agree(&mut sync, &[group("review", &["alpha", "beta"])])?;
        let agreed = library::Entries::from([("alpha".into(), Value::Null)]);
        let previous = sync.base.clone();
        let mut map = Map::new();
        for i in 0..2 {
            if i == 1 {
                map.insert("skillGroups".into(), json!([]));
            }
            let plan = sync.merge(&mut map, &agreed, &BTreeSet::new(), false)?;
            assert!(!plan.save && !plan.upload);
            assert_eq!(plan.report.unwrap().1["skipped"], json!(true));
            assert_eq!(sync.base, previous);
            assert_eq!(sync.local, [group("review", &["alpha", "beta"])]);
        }
        let id = "beta".to_owned();
        map.insert("skillGroups".into(), json!(sync.local));
        let plan = sync.merge(&mut map, &agreed, &BTreeSet::from([&id]), false)?;
        assert!(plan.save && plan.upload);
        assert_eq!(sync.local, [group("review", &["alpha"])]);
        assert_eq!(map.get("skillGroups"), Some(&json!(sync.local)));
        Ok(())
    }
}
