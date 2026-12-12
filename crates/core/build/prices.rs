//! Intern repeated tariffs and token limits in a shared index at build time.
use super::Catalog;
use nextjson::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
};

fn rates(row: &Value) -> Option<String> {
    let read = |key| row.get(key)?.as_f64().filter(|n| (0.0..=1e9).contains(n));
    let input = read("input")?;
    let output = read("output")?;
    let cache_read = read("cache_read");
    let cache_write = read("cache_write");
    if input == 0.
        && output == 0.
        && ["reasoning", "input_audio", "output_audio"]
            .iter()
            .any(|k| read(k).is_some_and(|v| v > 0.))
    {
        return None;
    }
    Some(format!(
        "Prices {{ input:{input:?}, output:{output:?}, cache_read:{cache_read:?}, cache_write:{cache_write:?}, cache_write_1h:None }}"
    ))
}

fn tariff(cost: &Value) -> Option<String> {
    let base = rates(cost)?;
    let mut tiers = BTreeMap::new();
    for item in cost
        .get("tiers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if item.pointer("/tier/type").and_then(Value::as_str) == Some("context") {
            let above = item
                .pointer("/tier/size")?
                .as_number()?
                .as_u64()
                .filter(|n| *n > 0)?;
            tiers.insert(above, rates(item)?);
        }
    }
    let mut text = format!("({base}, &[");
    for (above, price) in tiers {
        text.push_str(&format!("PriceTier {{ above:{above}, prices:{price} }},"));
    }
    text.push_str("])");
    Some(text)
}

pub(super) fn generate(catalogs: &BTreeMap<String, Catalog>) -> std::io::Result<()> {
    let mut out = BufWriter::new(File::create(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("catalog_prices.rs"),
    )?);
    let makers: BTreeSet<_> = catalogs
        .values()
        .flat_map(|c| c.models.values())
        .filter_map(|m| {
            m.canonical_model_id
                .as_deref()?
                .split_once('/')
                .map(|p| p.0)
        })
        .collect();
    let mut indexes = BTreeMap::new();
    let mut sizes = BTreeMap::new();
    let mut traits = BTreeMap::new();
    let mut native = BTreeMap::new();
    let mut rows = BTreeMap::new();
    let mut endpoints = BTreeMap::new();
    let mut qualified = Vec::new();
    // Published decimal rates can happen to resemble mathematical constants.
    writeln!(
        out,
        "#[allow(clippy::approx_constant)]\nstatic TARIFFS: &[(Prices, &[PriceTier])] = &["
    )?;
    for (provider, catalog) in catalogs {
        if let Some(api) = catalog.api.as_deref().filter(|s| s.starts_with("https://")) {
            endpoints
                .entry(api.trim_end_matches('/'))
                .and_modify(|entry| *entry = None)
                .or_insert(Some(provider.as_str()));
        }
        for (id, model) in &catalog.models {
            // Zero marks missing metadata. A model may publish limits only.
            let price = if let Some(rate) = model.cost.as_ref().and_then(tariff) {
                let next = u16::try_from(indexes.len() + 1).expect("catalog tariff index");
                if let Some(index) = indexes.get(&rate) {
                    *index
                } else {
                    writeln!(out, "{rate},")?;
                    indexes.insert(rate, next);
                    next
                }
            } else {
                0
            };
            let limit = |field| {
                model
                    .limit
                    .as_ref()?
                    .get(field)?
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)
            };
            let pair = (limit("context"), limit("output"));
            let size = if pair == (None, None) {
                0
            } else {
                let next = u16::try_from(sizes.len() + 1).expect("catalog size index");
                *sizes.entry(pair).or_insert(next)
            };
            let released = model
                .release_date
                .as_deref()
                .and_then(|date| {
                    let digits = date.replace('-', "");
                    (digits.len() == 8)
                        .then(|| digits.parse::<u32>().ok())
                        .flatten()
                })
                .unwrap_or_default();
            let modalities = |key| model.modalities.as_ref()?.get(key)?.as_array();
            let images = modalities("input")
                .is_some_and(|values| values.iter().any(|v| v.as_str() == Some("image")));
            let non_text = modalities("output").is_some_and(|values| {
                !values.is_empty() && !values.iter().any(|v| v.as_str() == Some("text"))
            });
            let details = (released, model.reasoning.unwrap_or(false), images, non_text);
            let next = u16::try_from(traits.len() + 1).expect("catalog traits index");
            let info = if details == Default::default() {
                0
            } else {
                *traits.entry(details).or_insert(next)
            };
            let index = (price, size, info);
            if index == (0, 0, 0) {
                continue;
            }
            rows.insert((provider.as_str(), id.as_str()), index);
            // Only a maker's own exact, unambiguous ID can be used outside its catalog.
            if makers.contains(provider.as_str())
                && !id.contains('/')
                && model
                    .canonical_model_id
                    .as_deref()
                    .and_then(|s| s.split_once('/'))
                    .is_none_or(|(maker, _)| maker == provider)
            {
                qualified.push((format!("{provider}/{id}"), index));
                native
                    .entry(id.as_str())
                    .and_modify(|v: &mut (u16, u16, u16)| {
                        if v.0 != price {
                            v.0 = 0;
                        }
                        if v.1 != size {
                            v.1 = 0;
                        }
                        if v.2 != info {
                            v.2 = 0;
                        }
                    })
                    .or_insert(index);
            }
        }
    }
    for (name, index) in &qualified {
        rows.insert(("", name.as_str()), *index);
    }
    for (id, index) in native {
        if index != (0, 0, 0) {
            rows.insert(("", id), index);
        }
    }
    writeln!(out, "];\nstatic SIZES: &[(Option<u32>,Option<u32>)] = &[")?;
    let mut ordered = sizes.into_iter().collect::<Vec<_>>();
    ordered.sort_unstable_by_key(|(_, i)| *i);
    for (pair, _) in ordered {
        writeln!(out, "{pair:?},")?;
    }
    writeln!(out, "];\nstatic TRAITS: &[CatalogTraits] = &[")?;
    let mut ordered = traits.into_iter().collect::<Vec<_>>();
    ordered.sort_unstable_by_key(|(_, i)| *i);
    for ((released, reasoning, images, non_text), _) in ordered {
        writeln!(
            out,
            "CatalogTraits{{released:{released},reasoning:{reasoning},images:{images},non_text:{non_text}}},"
        )?;
    }
    writeln!(out, "];\nstatic MODEL_INDEX: &[CatalogEntry] = &[")?;
    for (key, index) in rows {
        writeln!(out, "({key:?},{index:?}),")?;
    }
    writeln!(out, "];")?;
    writeln!(out, "static CATALOG_APIS: &[(&str, &str)] = &[")?;
    for (api, provider) in endpoints {
        if let Some(name) = provider
            && !name.split('-').any(|s| s == "plan")
            && !matches!(name, "github-copilot" | "opencode-go")
        {
            writeln!(out, "({api:?},{name:?}),")?;
        }
    }
    writeln!(out, "];")?;
    out.flush()
}
