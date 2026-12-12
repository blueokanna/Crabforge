//! The window advertised to clients is independent of the limits of each
//! upstream candidate. Only the latter determine where a request fits.
use super::Config;
use anyhow::ensure;
use nextjson::{NsonDeserialize, NsonSchema, NsonSerialize, Value};
use std::{fmt, num::NonZeroU32, str::FromStr};

pub fn parse_tokens(input: &str) -> Result<u64, String> {
    let (count, factor) = if let Some(n) = input.strip_suffix(['k', 'K']) {
        (n, 1000)
    } else if let Some(n) = input.strip_suffix(['m', 'M']) {
        (n, 1_000_000)
    } else {
        (input, 1)
    };
    count
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .filter(|n| *n > 0)
        .ok_or_else(|| "expected positive tokens, optionally suffixed k or m".into())
}

pub fn parse_limit(input: &str) -> Result<u32, String> {
    u32::try_from(parse_tokens(input)?).map_err(|_| "token limit exceeds 4294967295".into())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Compact {
    #[default]
    On,
    Off,
    Window,
    At(NonZeroU32),
}

impl Compact {
    pub fn supports_policy(client: &str) -> bool {
        matches!(client, "codex" | "claude" | "grok")
    }

    pub fn supports_percent(client: &str) -> bool {
        Self::supports_policy(client) || client == "qwen"
    }
}

impl FromStr for Compact {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "on" => Ok(Self::On),
            "off" => Ok(Self::Off),
            "window" => Ok(Self::Window),
            _ => Ok(Self::At(
                NonZeroU32::new(parse_limit(s)?).expect("positive threshold"),
            )),
        }
    }
}

impl NsonSchema for Compact {
    const SCHEMA: nextjson::TypeSchema = Value::SCHEMA;
}

impl NsonSerialize for Compact {
    fn nextencode<E: nextjson::FormatEncoder>(&self, encoder: &mut E) -> Result<(), E::Error> {
        match self {
            Self::At(n) => n.get().nextencode(encoder),
            Self::On => encoder.write_str("on"),
            Self::Off => encoder.write_str("off"),
            Self::Window => encoder.write_str("window"),
        }
    }
}

impl<'de> NsonDeserialize<'de> for Compact {
    fn nextdecode_into<D: nextjson::FormatDecoder<'de>>(
        decoder: &mut D,
        slot: &mut nextjson::DecodeSlot<Self>,
    ) -> Result<(), D::Error> {
        let raw = Value::nextdecode(decoder)?;
        let value = raw.as_str().and_then(|s| s.parse().ok()).or_else(|| {
            raw.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .and_then(NonZeroU32::new)
                .map(Self::At)
        });
        slot.write(value.ok_or_else(|| {
            nextjson::Error::custom("expected on, off, window or a positive compaction threshold")
        })?);
        Ok(())
    }
}

impl Config {
    pub(crate) fn compact_policy(&self, agent: &str) -> Compact {
        self.agent_compact
            .get(agent)
            .copied()
            .or(self.compact)
            .unwrap_or_default()
    }

    pub(super) fn validate_client_limits(&self) -> anyhow::Result<()> {
        for (agent, windows) in &self.agent_windows {
            ensure!(
                crate::agents::CLIENTS.iter().any(|(id, _)| *id == agent),
                "unknown client {agent:?}"
            );
            for (id, n) in windows {
                ensure!(
                    *n > 0 && (super::valid_model_ref(id) || super::valid_model_id(id)),
                    "invalid client window for {id:?}"
                );
            }
        }
        for (id, n) in &self.model_compact {
            ensure!(
                *n > 0
                    && (super::valid_model_ref(id)
                        || id
                            .strip_prefix("group/")
                            .is_some_and(super::valid_group_name)),
                "invalid compaction threshold for {id:?}"
            );
        }
        for agent in self.agent_compact.keys() {
            ensure!(
                Compact::supports_policy(agent),
                "unsupported compaction client {agent:?}"
            );
        }
        for agent in self.agent_compact_pct.keys() {
            ensure!(
                Compact::supports_percent(agent),
                "unsupported compaction percentage for {agent:?}"
            );
        }
        ensure!(
            self.agent_compact_pct
                .values()
                .all(|n| (1..=100).contains(n)),
            "compaction percentage must be between 1 and 100"
        );
        Ok(())
    }

    pub(super) fn rename_client_limits(
        &mut self,
        rename: impl Fn(&str) -> Option<String>,
    ) -> anyhow::Result<()> {
        for limits in self
            .agent_windows
            .values_mut()
            .chain(std::iter::once(&mut self.model_compact))
        {
            for (id, n) in std::mem::take(limits) {
                let id = rename(&id).unwrap_or(id);
                ensure!(
                    limits.insert(id.clone(), n).is_none_or(|old| old == n),
                    "conflicting client limits for {id:?}"
                );
            }
        }
        Ok(())
    }

    pub(crate) fn agent_window(&self, agent: &str, id: &str) -> Option<u32> {
        let sizes = self.agent_windows.get(agent)?;
        let canonical = self.canonical_auto_ref(id);
        let target = canonical.as_deref().unwrap_or(id);
        sizes
            .get(id)
            .or_else(|| canonical.as_ref().and_then(|key| sizes.get(key)))
            .or_else(|| {
                let (provider, model) = target.split_once('/')?;
                sizes
                    .get(model)
                    .filter(|_| provider != "group")
                    .or_else(|| sizes.get(&format!("{provider}/*")))
            })
            .or_else(|| sizes.get("*"))
            .copied()
    }

    pub(crate) fn provider_compact(&self, provider: &str, model: &str) -> Option<NonZeroU32> {
        if self.model_compact.is_empty() {
            return None;
        }
        self.model_compact
            .get(&format!("{provider}/{model}"))
            .or_else(|| self.model_compact.get(&format!("{provider}/*")))
            .copied()
            .and_then(NonZeroU32::new)
    }
}

#[derive(Debug, Copy, Clone, Default, Eq, PartialEq)]
pub enum GroupContext {
    #[default]
    Largest,
    Smallest,
    Fixed(NonZeroU32),
}

impl FromStr for GroupContext {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "largest" => Ok(Self::Largest),
            "smallest" => Ok(Self::Smallest),
            _ => Ok(Self::Fixed(
                NonZeroU32::new(parse_limit(s)?).expect("positive limit"),
            )),
        }
    }
}

impl fmt::Display for GroupContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Largest => f.write_str("largest"),
            Self::Smallest => f.write_str("smallest"),
            Self::Fixed(n) => n.fmt(f),
        }
    }
}

impl NsonSchema for GroupContext {
    const SCHEMA: nextjson::TypeSchema = Value::SCHEMA;
}

impl NsonSerialize for GroupContext {
    fn nextencode<E: nextjson::FormatEncoder>(&self, encoder: &mut E) -> Result<(), E::Error> {
        match self {
            Self::Fixed(n) => n.get().nextencode(encoder),
            _ => encoder.write_str(&self.to_string()),
        }
    }
}

impl<'de> NsonDeserialize<'de> for GroupContext {
    fn nextdecode_into<D: nextjson::FormatDecoder<'de>>(
        decoder: &mut D,
        slot: &mut nextjson::DecodeSlot<Self>,
    ) -> Result<(), D::Error> {
        let raw = Value::nextdecode(decoder)?;
        let parsed = if let Some(s) = raw.as_str() {
            s.parse().ok()
        } else {
            raw.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .and_then(NonZeroU32::new)
                .map(Self::Fixed)
        };
        slot.write(parsed.ok_or_else(|| {
            nextjson::Error::custom("expected largest, smallest or a positive group window")
        })?);
        Ok(())
    }
}
