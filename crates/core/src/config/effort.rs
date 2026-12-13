use super::{Config, Provider, valid_model_ref};
use anyhow::{Result, ensure};
use std::collections::HashSet;

pub(crate) fn rank(level: &str) -> Option<u8> {
    Some(match level {
        "none" => 0,
        "minimal" => 1,
        "low" | "light" => 2,
        "medium" => 3,
        "high" => 4,
        "xhigh" | "extra_high" => 5,
        "max" => 6,
        "ultra" => 7,
        _ => return None,
    })
}

pub(crate) fn fitted<'a>(
    requested: &str,
    levels: impl Iterator<Item = &'a str>,
) -> Option<&'a str> {
    let desired = rank(requested)?;
    levels
        .filter_map(|level| {
            let place = rank(level)?;
            (1..=6).contains(&place).then_some((level, place))
        })
        .min_by_key(|&(level, place)| {
            (desired.abs_diff(place), level != requested, u8::MAX - place)
        })
        .map(|(level, _)| level)
}

pub(super) fn validate_levels(levels: &[String], catalog: bool) -> Result<()> {
    let mut seen = HashSet::new();
    for level in levels {
        ensure!(
            rank(level).is_some()
                && (catalog || !matches!(level.as_str(), "light" | "extra_high" | "ultra")),
            "unsupported reasoning level {level:?}"
        );
        ensure!(seen.insert(level), "duplicate reasoning level {level:?}");
    }
    Ok(())
}

impl Config {
    pub(crate) fn model_levels<'a>(&'a self, provider: &'a Provider, model: &str) -> &'a [String] {
        // ACP only accepts an exact selector. A standalone selector (including
        // a `-tiered` name) cannot honor independent reasoning controls.
        if provider.antigravity_selectors() && !provider.model_variants.contains_key(model) {
            return &[];
        }
        provider
            .model_reasoning_levels
            .get(model)
            .filter(|levels| !levels.is_empty())
            .or_else(|| {
                (!self.model_efforts.is_empty())
                    .then(|| self.model_efforts.get(&format!("{}/{model}", provider.id)))
                    .flatten()
            })
            .map_or(&[], Vec::as_slice)
    }

    pub fn set_model_efforts(&mut self, id: &str, levels: Vec<String>) -> Result<()> {
        ensure!(valid_model_ref(id), "invalid model reference {id:?}");
        let (provider, model) = id.split_once('/').expect("validated model reference");
        ensure!(
            self.providers
                .iter()
                .any(|p| p.id == provider && p.models.iter().any(|m| m == model)),
            "unknown model {id:?}"
        );
        validate_levels(&levels, false)?;
        if levels.is_empty() {
            self.model_efforts.remove(id);
        } else {
            self.model_efforts.insert(id.to_owned(), levels);
        }
        Ok(())
    }
}
