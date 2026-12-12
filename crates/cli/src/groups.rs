use anyhow::{Context, Result};
use crabforge_core::config::Config;
use std::{io::Read, path::PathBuf};

pub(super) fn read_definition(file: Option<PathBuf>) -> Result<String> {
    let reader: Box<dyn Read> = match file {
        Some(path) if path.as_os_str() != "-" => Box::new(std::fs::File::open(path)?),
        _ => Box::new(std::io::stdin().lock()),
    };
    let mut text = String::new();
    reader
        .take(crabforge_core::config::MAX_CONFIG as u64 + 1)
        .read_to_string(&mut text)?;
    anyhow::ensure!(
        text.len() <= crabforge_core::config::MAX_CONFIG,
        "group definition exceeds 1 MiB"
    );
    Ok(text)
}

pub(super) fn show(config: &Config, id: &str) -> Result<()> {
    let groups = config.resolved_groups();
    let name = config.group_name(id);
    let name = if groups.members.contains_key(&name) {
        &name
    } else if let Some((name, _)) = config
        .group_labels
        .iter()
        .find(|(_, label)| label.to_lowercase() == id.to_lowercase())
    {
        name
    } else if config.hidden_auto_groups.contains(&name) {
        println!("group/{name}\tremoved");
        println!("restore\tcarbforge-cli group restore {name}");
        return Ok(());
    } else {
        anyhow::bail!("unknown route group {id}");
    };
    let canonical = format!("group/{name}");
    let public = groups.public_refs.get(&canonical).unwrap_or(&canonical);
    let members = groups.display_members(config, name);
    let label = config.group_labels.get(name).unwrap_or(name);
    println!("{label}\t{public}");
    if config.disabled_groups.contains(name) {
        println!("state\toff");
    }
    if !config.groups.contains_key(name) {
        println!("source\tautomatic");
    }
    if let Some(binding) = config.group_templates.get(name) {
        println!("template\t{}", binding.kind);
    }
    if let Some(note) = config.group_notes.get(name) {
        println!("note\t{note}");
    }
    match config.group_first_content.get(name).copied().unwrap_or(0) {
        -1 => println!("first-content\twait"),
        0 if config.default_group_first_content > 0 => {
            println!(
                "first-content\t{} s (default)",
                config.default_group_first_content
            );
        }
        0 => (),
        seconds => println!("first-content\t{seconds} s"),
    }
    match config.group_patience.get(name).copied().unwrap_or(0) {
        -1 => println!("patience\toff"),
        0 if config.default_group_patience >= 0 => {
            let seconds = match config.default_group_patience {
                0 => 60,
                seconds => seconds,
            };
            println!("patience\t{seconds} s (default)");
        }
        0 => (),
        seconds => println!("patience\t{seconds} s"),
    }
    let weights = config.group_weights.get(name);
    let pick = config.group_picks.get(name);
    let routing = config.group_strategy(name);
    println!("routing\t{routing}");
    if let Some(window) = config.group_context.get(name) {
        println!("context\t{window}");
    }
    if let Some(limit) = config.model_compact.get(&format!("group/{name}")) {
        println!("compact\t{limit}");
    }
    if let Some(policy) = config.group_affinity.get(name) {
        println!(
            "stays\t{}",
            nextjson::to_string(policy)
                .map_err(anyhow::Error::msg)?
                .trim_matches('"')
        );
    }
    if let Some(rules) = config
        .group_rules
        .get(name)
        .filter(|rules| !rules.is_empty())
    {
        println!("rules\t{}", rules.len());
    }
    for rule in config.group_match.get(name).into_iter().flatten() {
        println!("match\t{}\t{}", rule.as_str(), config.pattern_hits(rule));
    }
    if config.group_unlists.contains(name) {
        println!("listed members\tno");
    }
    if let Some(pick) = pick
        && !members.is_empty()
    {
        let selected = members
            .iter()
            .find(|m| *m == pick)
            .or(members.first())
            .context("empty manual group")?;
        println!("pick\t{selected}");
    }
    for (i, member) in members.iter().enumerate() {
        print!("{}\t{member}", i + 1);
        if let Some(weights) = weights {
            print!("\tweight={}", weights.get(member).unwrap_or(&1));
        }
        if config
            .group_off
            .get(name)
            .is_some_and(|off| off.contains(member))
        {
            print!("\toff");
        }
        println!();
    }
    for parent in groups.ordered_names(&config.group_display_order) {
        if groups.members[parent].contains(&canonical) {
            let id = format!("group/{parent}");
            println!("used by\t{}", groups.public_refs.get(&id).unwrap_or(&id));
        }
    }
    Ok(())
}
