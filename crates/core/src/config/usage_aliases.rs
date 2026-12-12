//! Usage aliases change aggregation labels only. Resolve chains once per
//! gateway catalog or historical report, without recursive graph traversal.
use super::groups::accounting_name as normalized;
use super::{Config, valid_model_id};
use anyhow::{Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct UsageAliases(BTreeMap<String, String>);

fn checked(name: &str) -> Result<String> {
    let key = normalized(name);
    ensure!(
        valid_model_id(name) && !name.contains('/') && !key.is_empty() && name != "*",
        "expected a model ID without a provider"
    );
    Ok(key)
}

impl UsageAliases {
    pub(crate) fn compile(cfg: &Config) -> Result<Self> {
        let mut edges = BTreeMap::new();
        for (source, target) in &cfg.usage_aliases {
            let (id, next) = (checked(source)?, checked(target)?);
            ensure!(
                edges.insert(id, (next, target)).is_none(),
                "duplicate usage alias {source}"
            );
        }
        let mut labels = BTreeMap::<String, String>::new();
        for start in edges.keys() {
            if labels.contains_key(start) {
                continue;
            }
            let mut seen = BTreeSet::new();
            let mut current = start;
            let label = loop {
                ensure!(seen.insert(current), "usage alias cycle at {current}");
                let (next, name) = &edges[current];
                if let Some(label) = labels.get(next) {
                    break label.clone();
                }
                if !edges.contains_key(next) {
                    labels.insert(next.clone(), (*name).clone());
                    break (*name).clone();
                }
                current = next;
            };
            for source in seen {
                labels.insert(source.clone(), label.clone());
            }
        }
        Ok(Self(labels))
    }

    pub(crate) fn get(&self, model: &str) -> Option<&str> {
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&normalized(model)).map(String::as_str)
    }
}

impl Config {
    pub fn usage_alias(&self, model: &str) -> Option<&str> {
        let key = normalized(model);
        self.usage_aliases
            .iter()
            .find(|(source, _)| normalized(source) == key)
            .map(|(_, target)| target.as_str())
    }

    pub fn usage_label(&self, model: &str) -> Result<String> {
        checked(model)?;
        Ok(UsageAliases::compile(self)?
            .get(model)
            .unwrap_or(model)
            .to_owned())
    }

    pub fn set_usage_alias(&mut self, model: &str, target: Option<&str>) -> Result<()> {
        let key = checked(model)?;
        let previous = self.usage_aliases.clone();
        self.usage_aliases.retain(|id, _| normalized(id) != key);
        if let Some(target) = target {
            self.usage_aliases.insert(model.into(), target.into());
        }
        if let Err(error) = UsageAliases::compile(self) {
            self.usage_aliases = previous;
            return Err(error);
        }
        Ok(())
    }
}
