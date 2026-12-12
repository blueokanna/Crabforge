use anyhow::{Context, Result, ensure};
use crabforge_core::{
    config::{self, Config, PriceTier},
    usage::Prices,
};
use nextjson::{Value, json};
use std::path::{Path, PathBuf};

fn edit_limits(
    dir: &Path,
    write: bool,
    change: impl FnOnce(&mut Config) -> Result<Value>,
) -> Result<()> {
    let previous = config::snapshot(dir)?;
    let mut cfg = Config::parse(&previous)?;
    let result = change(&mut cfg)?;
    if write {
        cfg.validate()?;
        config::save(dir, &previous, &cfg.to_json()?)?;
    }
    println!("{result}");
    Ok(())
}

pub(super) fn windows(dir: &Path, agent: String, values: Vec<String>) -> Result<()> {
    ensure!(
        crabforge_core::agents::CLIENTS
            .iter()
            .any(|(id, _)| *id == agent),
        "unknown client {agent:?}"
    );
    edit_limits(dir, !values.is_empty(), |cfg| {
        if values == ["off"] {
            cfg.agent_windows.remove(&agent);
        } else if !values.is_empty() {
            let mut windows = std::collections::BTreeMap::new();
            for entry in &values {
                let (id, raw) = entry.rsplit_once('=').unwrap_or(("*", entry));
                let n = config::parse_limit(raw).map_err(anyhow::Error::msg)?;
                ensure!(
                    windows.insert(id.to_owned(), n).is_none(),
                    "duplicate window {id:?}"
                );
            }
            cfg.agent_windows.insert(agent.clone(), windows);
        }
        Ok(json!(cfg.agent_windows.get(&agent)))
    })
}

pub(super) fn threshold(raw: &str) -> Result<u32, String> {
    if raw == "default" {
        Ok(0)
    } else {
        config::parse_limit(raw)
    }
}

pub(super) fn compact_at(dir: &Path, args: super::ModelLimit) -> Result<()> {
    edit_limits(dir, args.reset || args.tokens.is_some(), |cfg| {
        let (provider, model) = args
            .id
            .split_once('/')
            .context("expected a model or group ID")?;
        if provider == "group" {
            ensure!(
                cfg.resolved_groups().members.contains_key(model),
                "unknown group"
            );
        } else {
            ensure!(
                cfg.providers.iter().any(|p| p.id == provider),
                "unknown provider"
            );
        }
        if args.reset {
            cfg.model_compact.remove(&args.id);
        }
        if let Some(n) = args.tokens {
            cfg.model_compact.insert(args.id.clone(), n);
        }
        Ok(json!(cfg.model_compact.get(&args.id)))
    })
}

pub(super) fn compact(dir: &Path, target: Option<String>, policy: Option<String>) -> Result<()> {
    let agent = target
        .as_deref()
        .filter(|s| config::Compact::supports_policy(s));
    let raw = if agent.is_some() {
        policy.as_deref()
    } else {
        ensure!(policy.is_none(), "expected codex, claude or grok");
        target.as_deref()
    };
    edit_limits(dir, raw.is_some(), |cfg| {
        if let Some(agent) = agent {
            match raw {
                Some("every") => {
                    cfg.agent_compact.remove(agent);
                }
                Some(s) => {
                    cfg.agent_compact
                        .insert(agent.to_owned(), s.parse().map_err(anyhow::Error::msg)?);
                }
                None => (),
            }
            return Ok(
                json!({"client":agent,"policy":cfg.agent_compact.get(agent).copied().or(cfg.compact).unwrap_or_default(),"inherited":!cfg.agent_compact.contains_key(agent)}),
            );
        }
        if let Some(s) = raw {
            cfg.compact = Some(s.parse().map_err(anyhow::Error::msg)?);
        }
        Ok(json!({"policy":cfg.compact.unwrap_or_default(),"clients":cfg.agent_compact}))
    })
}

pub(super) fn compact_pct(dir: &Path, agent: String, percent: Option<String>) -> Result<()> {
    ensure!(
        config::Compact::supports_percent(&agent),
        "expected codex, claude, grok or qwen"
    );
    edit_limits(dir, percent.is_some(), |cfg| {
        match percent.as_deref() {
            Some("default") => {
                cfg.agent_compact_pct.remove(&agent);
            }
            Some(raw) => {
                cfg.agent_compact_pct
                    .insert(agent.clone(), raw.strip_suffix('%').unwrap_or(raw).parse()?);
            }
            None => (),
        }
        Ok(json!(cfg.agent_compact_pct.get(&agent)))
    })
}

pub(super) fn limit(dir: &Path, args: super::ModelLimit, output: bool) -> Result<()> {
    let (provider, model) = args
        .id
        .split_once('/')
        .filter(|(_, m)| !m.is_empty())
        .context("expected provider/model")?;
    let previous = config::snapshot(dir)?;
    let mut cfg = Config::parse(&previous)?;
    let p = cfg
        .providers
        .iter_mut()
        .find(|p| p.id == provider)
        .context("unknown provider")?;
    let values = if output {
        &mut p.outputs
    } else {
        &mut p.contexts
    };
    if args.reset {
        values.remove(model);
    }
    if let Some(n) = args.tokens {
        values.insert(model.to_owned(), n);
    }
    let (window, reply) = p.token_limits(model);
    if args.reset || args.tokens.is_some() {
        cfg.validate()?;
        config::save(dir, &previous, &cfg.to_json()?)?;
    }
    println!("{}", json!(if output { reply } else { window }));
    Ok(())
}

pub fn parse(raw: &str) -> Result<Prices> {
    let rates = raw
        .split(',')
        .map(|s| s.trim().parse::<f64>())
        .collect::<Result<Vec<_>, _>>()?;
    ensure!(
        (4..=5).contains(&rates.len()),
        "expected input,output,cache_read,cache_write[,cache_write_1h]"
    );
    Ok(Prices {
        input: rates[0],
        output: rates[1],
        cache_read: Some(rates[2]),
        cache_write: Some(rates[3]),
        cache_write_1h: rates.get(4).copied(),
    })
}

fn tier(pair: &[String; 2]) -> Result<PriceTier> {
    let above = config::parse_tokens(&pair[0]).map_err(anyhow::Error::msg)?;
    Ok(PriceTier {
        above,
        prices: parse(&pair[1])?,
    })
}

pub fn list(cfg: &Config) -> Result<()> {
    let mut values = nextjson::to_value(&cfg.model_prices).map_err(anyhow::Error::msg)?;
    for (id, tiers) in &cfg.model_price_tiers {
        values
            .get_mut(id)
            .and_then(Value::as_object_mut)
            .context("missing base price")?
            .insert("tiers".into(), json!(tiers));
    }
    println!("{values}");
    Ok(())
}

pub fn model(
    dir: &Path,
    id: &str,
    price: Option<Prices>,
    tiers: &[String],
    reset: bool,
) -> Result<()> {
    let (provider, model) = id.split_once('/').context("expected provider/model")?;
    let previous = config::snapshot(dir)?;
    let mut cfg = Config::parse(&previous)?;
    if let Some(price) = price {
        cfg.model_prices.insert(id.into(), price);
    } else if reset {
        cfg.model_prices.remove(id);
    }
    if !tiers.is_empty() {
        let (pairs, rest) = tiers.as_chunks::<2>();
        ensure!(rest.is_empty(), "each tier requires a threshold and prices");
        let mut parsed = pairs.iter().map(tier).collect::<Result<Vec<_>>>()?;
        parsed.sort_by_key(|t| t.above);
        cfg.model_price_tiers.insert(id.into(), parsed);
    } else if price.is_some() || reset {
        cfg.model_price_tiers.remove(id);
    }
    if reset || price.is_some() || !tiers.is_empty() {
        cfg.validate()?;
        config::save(dir, &previous, &cfg.to_json()?)?;
    }
    let quote = cfg
        .providers
        .iter()
        .find(|p| p.id == provider)
        .and_then(|p| cfg.quote(p, model, Default::default()));
    let Some(prices) = quote
        .as_ref()
        .map(|q| q.prices)
        .or_else(|| cfg.model_prices.get(id).copied())
    else {
        println!("null");
        return Ok(());
    };
    let mut result = json!(prices);
    let fields = result.as_object_mut().context("invalid model price")?;
    fields.insert(
        "source".into(),
        json!(quote.as_ref().map_or("override", |q| q.source)),
    );
    if let Some(q) = quote {
        fields.insert("multiplier".into(), json!(q.multiplier));
        if !q.tiers.is_empty() {
            fields.insert(
                "tiers".into(),
                json!(
                    q.tiers
                        .iter()
                        .map(|t| PriceTier {
                            above: t.above,
                            prices: q.for_input(t.above.saturating_add(1))
                        })
                        .collect::<Vec<_>>()
                ),
            );
        }
    }
    println!("{result}");
    Ok(())
}

pub fn provider(
    dir: &Path,
    id: &str,
    rate: Option<f64>,
    windows: Option<PathBuf>,
    reset: bool,
) -> Result<()> {
    let previous = config::snapshot(dir)?;
    let mut cfg = Config::parse(&previous)?;
    let p = cfg
        .providers
        .iter_mut()
        .find(|p| p.id == id)
        .context("unknown provider")?;
    let save = reset || rate.is_some() || windows.is_some();
    if reset {
        p.price_rate = None;
        p.rate_windows.clear();
    }
    if let Some(n) = rate {
        p.price_rate = Some(n);
    }
    if let Some(path) = windows {
        let text = super::groups::read_definition(Some(path))?;
        p.rate_windows = nextjson::from_str(&text).map_err(anyhow::Error::msg)?;
    }
    let result = json!({"id":id,"price_rate":p.price_rate,"rate_windows":p.rate_windows});
    if save {
        cfg.validate()?;
        config::save(dir, &previous, &cfg.to_json()?)?;
    }
    println!("{result}");
    Ok(())
}
