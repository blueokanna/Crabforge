//! A model change may select from an existing gateway menu. Unlike client
//! setup it cannot connect a client, replace a menu or accept a file path.
use super::*;
use crate::config::{Config, ResolvedGroups};
use sha2::{Digest, Sha256};

mod claude;
mod sync;
pub(crate) use sync::sync;

struct Selection {
    model: String,
    effort: Option<String>,
    edits: Vec<Edit>,
}

fn effort_field(client: Client) -> bool {
    matches!(
        client,
        Client::Codex | Client::Antigravity | Client::Agy | Client::Grok | Client::Claude
    )
}

fn connected(ok: bool) -> Result<()> {
    ensure!(ok, "unmanaged client or unavailable selection");
    Ok(())
}

pub(crate) fn agents(
    root: &Path,
    cfg: &Config,
    groups: &ResolvedGroups,
    active: &dyn Fn() -> bool,
) -> Result<Vec<Value>> {
    let catalog = native_protocols(cfg, groups)?;
    let mut agents = Vec::new();
    for &(id, name) in crate::agents::CLIENTS {
        let Ok(client) = Client::parse(id) else {
            continue;
        };
        if client == Client::Dsh {
            continue;
        } // DSH installs a catalog without a default field.
        ensure!(active(), "cancelled");
        let current = inspect(root, cfg, &catalog, client, None).ok();
        let mut fields = Vec::new();
        if let Some(current) = &current {
            // Never echo free-form native values, even in a connected file.
            let model = catalog
                .get(&current.model)
                .filter(|p| p.text)
                .map_or("", |_| current.model.as_str());
            fields.push(json!({"key":"model","value":model,"settable":true}));
            if let Some(effort) = &current.effort {
                fields.push(json!({"key":"effort","value":effort,"settable":true}));
            }
            if client == Client::Agy {
                let subagent = catalog
                    .get(&cfg.agy_subagent)
                    .filter(|p| p.text)
                    .map_or("", |_| cfg.agy_subagent.as_str());
                fields.push(json!({"key":"subagent","value":subagent,"settable":true}));
            }
        }
        agents.push(json!({"id":id,"name":name,"connected":current.is_some(),"fields":fields}));
    }
    Ok(agents)
}

pub(crate) fn set(
    root: &Path,
    cfg: &Config,
    agent: &str,
    field: &str,
    requested: &str,
    active: &dyn Fn() -> bool,
) -> Result<Value> {
    let client = Client::parse(agent)?;
    let (listed, catalog) = listed_models(cfg, &cfg.resolved_groups())?;
    if client == Client::Agy && field == "subagent" {
        let current = inspect(root, cfg, &catalog, client, None)?;
        connected(
            listed.contains(&current.model)
                && (requested.is_empty() || listed.iter().any(|id| id == requested)),
        )?;
        let changed = cfg.agy_subagent != requested;
        if changed {
            let mut updated = cfg.clone();
            updated.agy_subagent = requested.to_owned();
            updated.validate()?;
            ensure!(active(), "cancelled");
            config::write_settings(root, &updated)?;
        }
        return Ok(
            json!({"agent":agent,"field":field,"value":requested,"changed":changed,"restart":false}),
        );
    }
    let (model, effort) = match field {
        "model" => (requested.to_owned(), None),
        "effort" if effort_field(client) => {
            let current = inspect(root, cfg, &catalog, client, None)?;
            connected(current.effort.is_some())?;
            (current.model, Some(requested))
        }
        _ => bail!("unsupported client field"),
    };
    connected(listed.contains(&model))?;
    let selection = inspect(root, cfg, &catalog, client, Some((&model, effort)))?;
    connected(effort.is_none() || selection.model == model)?;
    let changed = (field != "model" || selection.model != model)
        && selection
            .edits
            .iter()
            .any(|e| e.before.as_ref() != Some(&e.updated));
    ensure!(active(), "cancelled");
    if changed {
        profiles::commit(&selection.edits)?;
    }
    Ok(json!({"agent":agent,"field":field,"value":requested,"changed":changed,"restart":changed}))
}

/// Validate the same native profile as the settings picker. Claude accepts a
/// snapshot via --settings. Codex loads its named profile via -p crabforge.
pub fn saved_launch(
    root: &Path,
    cfg: &Config,
    client: Client,
    profile: Option<&str>,
) -> Result<(crate::gateway::AgentCatalog, String, Option<Value>)> {
    ensure!(
        matches!(client, Client::Claude | Client::Codex)
            || client == Client::Gemini && profile.is_none(),
        "unsupported saved client"
    );
    let _lock = native_settings::lock(root)?;
    let catalog = crate::gateway::AgentCatalog::new(cfg, &cfg.resolved_groups(), client.id())?;
    let file = match (client, profile) {
        (Client::Claude, Some(path)) => PathBuf::from(path),
        (Client::Codex, Some(name)) => {
            ensure!(
                !name.is_empty()
                    && !name.starts_with('-')
                    && !name.contains(['/', '\\', ':'])
                    && !name.chars().any(char::is_control),
                "invalid Codex profile name"
            );
            codex_home()?.join(format!("{name}.config.toml"))
        }
        _ => client.default_path(root)?,
    };
    let file = native_settings::path(&file)?;
    let source = native_settings::read(&file)?
        .with_context(|| format!("run client-setup {} --model <id> first", client.id()))?;
    let gateway = gateway_root(cfg.listen, client.id());
    let (model, settings) = if client == Client::Gemini {
        let mut choice = launch::Profile::parse(&source, client)?;
        choice.resolve(cfg, &catalog.protocols);
        check_gemini_model(cfg.listen, &choice.model)?;
        (choice.model, None)
    } else if client == Client::Claude {
        let doc = jsonc::unique_document(&source)?;
        let model = claude_model(&doc, &gateway, None)?.to_owned();
        // Resolve an inherited effort against the current catalog in the
        // process-local snapshot, without rewriting the saved settings.
        let (_, snapshot) =
            claude::selection(&doc, &catalog.protocols, &model, Some((&model, None)))?;
        (model, snapshot)
    } else {
        let selection = codex_selection(
            file,
            source,
            &format!("{gateway}/v1"),
            &catalog.protocols,
            None,
        )?;
        (selection.model, None)
    };
    ensure!(
        catalog.ids.contains(&model)
            || cfg.is_variant_id(&model) && catalog.protocols.contains_key(&model),
        "saved model unavailable, run client-setup {} --model <id> again",
        client.id()
    );
    Ok((catalog, model, settings))
}

fn claude_model<'a>(doc: &'a Value, gateway: &str, desired: Option<&str>) -> Result<&'a str> {
    check_claude_credentials(doc)?;
    connected(
        doc.pointer("/env/ANTHROPIC_BASE_URL")
            .and_then(Value::as_str)
            == Some(gateway)
            && doc
                .get("env")
                .and_then(Value::as_object)
                .is_some_and(|env| {
                    env.keys().all(|s| {
                        s == "ANTHROPIC_BASE_URL" || !s.eq_ignore_ascii_case("ANTHROPIC_BASE_URL")
                    })
                }),
    )?;
    let rows = doc
        .pointer("/modelPicker/options")
        .and_then(Value::as_array)
        .context("missing picker")?;
    let ids = rows
        .iter()
        .map(|row| row.get("model")?.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .context("invalid picker")?;
    let model = doc
        .get("model")
        .map(|v| v.as_str().context("invalid model"))
        .transpose()?
        .unwrap_or_default();
    connected(
        !ids.is_empty()
            && doc
                .get("modelPicker")
                .is_some_and(|picker| crate::json::equivalent(picker, &claude_picker(&ids)))
            && desired.is_none_or(|id| ids.iter().any(|s| s == id))
            && (model.is_empty() || ids.iter().any(|s| s == model)),
    )?;
    Ok(model)
}

fn inspect(
    root: &Path,
    cfg: &Config,
    catalog: &Catalog,
    client: Client,
    request: Option<(&str, Option<&str>)>,
) -> Result<Selection> {
    connected(cfg.listen.port() != 0)?;
    let file = native_settings::path(&client.default_path(root)?)?;
    let source = native_settings::read(&file)?.context("missing client settings")?;
    if matches!(client, Client::Agy | Client::Gemini) {
        let mut profile = launch::Profile::parse(&source, client)?;
        profile.resolve(cfg, catalog);
        let model = profile.model.clone();
        let effort = if client == Client::Agy {
            agy::check_model(&model)?;
            let levels = agy::levels(cfg, catalog, &model).collect::<Vec<_>>();
            connected(profile.effort.is_empty() || levels.contains(&profile.effort.as_str()))?;
            (!levels.is_empty()).then(|| profile.effort.clone())
        } else {
            check_gemini_model(cfg.listen, &model)?;
            None
        };
        let mut edits = Vec::new();
        if let Some((id, wanted)) = request
            && (id != model || wanted.is_some())
        {
            profile.select(client, cfg, catalog, id, wanted.unwrap_or_default())?;
            edits.push(Edit {
                file,
                before: Some(source),
                updated: profile.encode()?,
            });
        }
        return Ok(Selection {
            model,
            effort,
            edits,
        });
    }
    if client == Client::Antigravity {
        return antigravity_selection(root, cfg, catalog, file, source, request);
    }
    let gateway = gateway_root(cfg.listen, client.id());
    let url = format!("{gateway}/v1");
    let desired = request.map(|(id, _)| id);
    let mut edits = Vec::new();
    let mut effort = None;
    let (model, updated) = match client {
        Client::Codex => return codex_selection(file, source, &url, catalog, request),
        Client::Grok => {
            let doc = toml_config::parse(&source)?;
            return grok_selection(
                file,
                source,
                doc,
                &url,
                |id| catalog.get(id).copied(),
                request,
            );
        }
        Client::Claude => {
            let doc = jsonc::unique_document(&source)?;
            let model = claude_model(&doc, &gateway, desired)?;
            let selection = claude::selection(&doc, catalog, model, request)?;
            effort = selection.0;
            let updated = selection
                .1
                .map(|updated| jsonc::sync_document(&source, &doc, &updated))
                .transpose()?;
            (model.to_owned(), updated)
        }
        Client::Opencode => {
            let doc = jsonc::unique_document(&source)?;
            let provider = doc
                .pointer("/providers/crabforge")
                .context("missing provider")?;
            let digest = hex::encode(Sha256::digest(file.as_os_str().as_encoded_bytes()));
            let receipt =
                native_settings::path(&root.join(format!("opencode-catalog-{digest}.sha256")))?;
            connected(
                native_settings::read(&receipt)?.as_deref() == Some(&catalog_digest(provider))
                    && provider
                        .pointer("/settings/baseURL")
                        .and_then(Value::as_str)
                        == Some(&url)
                    && provider.get("env") == Some(&json!([GATEWAY_KEY_ENV]))
                    && provider.pointer("/settings/apiKey").is_none()
                    && desired
                        .is_none_or(|id| provider.get("models").and_then(|m| m.get(id)).is_some()),
            )?;
            let model = doc
                .get("model")
                .map(|v| {
                    v.as_str()
                        .and_then(|s| s.strip_prefix("crabforge/"))
                        .context("external provider")
                })
                .transpose()?
                .unwrap_or_default();
            connected(
                model.is_empty() || provider.get("models").and_then(|m| m.get(model)).is_some(),
            )?;
            (
                model.to_owned(),
                desired
                    .map(|s| jsonc::set(&source, &[], "model", json!(format!("crabforge/{s}"))))
                    .transpose()?,
            )
        }
        Client::Qwen => qwen_selection(
            root,
            &file,
            &source,
            &jsonc::unique_document(&source)?,
            &url,
            desired,
            &mut edits,
        )?,
        _ => bail!("no editable default model"),
    };
    if let Some(updated) = updated
        && source != updated
    {
        edits.push(Edit {
            file,
            before: Some(source),
            updated,
        });
    }
    Ok(Selection {
        model,
        effort,
        edits,
    })
}

fn codex_selection(
    file: PathBuf,
    source: String,
    url: &str,
    live: &Catalog,
    request: Option<(&str, Option<&str>)>,
) -> Result<Selection> {
    let original = source
        .strip_prefix(CODEX_MANAGED)
        .context("unmanaged Codex profile")?;
    let mut doc = toml_config::parse(original)?;
    connected(codex::gateway_endpoint(&doc)? == url)?;
    let path = Path::new(
        doc.get("model_catalog_json")
            .and_then(|v| v.as_str())
            .context("missing catalog")?,
    );
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .context("missing catalog name")?;
    let hash = name
        .strip_prefix("crabforge-models-")
        .and_then(|s| s.strip_suffix(".json"))
        .context("custom catalog")?;
    let owned = file.with_file_name(name);
    connected(
        hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && native_settings::conventional_path(&owned) == path,
    )?;
    let catalog = native_settings::read(&owned)?.context("missing catalog")?;
    connected(hash == hex::encode(Sha256::digest(catalog.as_bytes())))?;
    let current = doc
        .get("model")
        .and_then(|v| v.as_str())
        .context("missing model")?
        .to_owned();
    let entries: Value = nextjson::from_str(&catalog).map_err(anyhow::Error::msg)?;
    let rows = entries
        .get("models")
        .and_then(Value::as_array)
        .context("missing models")?;
    let levels = |id: &str| -> Result<Vec<&'static str>> {
        let mut choices = rows
            .iter()
            .filter(|row| row.get("slug").and_then(Value::as_str) == Some(id));
        let row = choices.next().context("missing model")?;
        connected(choices.next().is_none())?;
        let menu = row
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
            .context("missing efforts")?;
        Ok(live
            .get(id)
            .copied()
            .unwrap_or_default()
            .effort_levels()
            .filter(|level| {
                menu.iter()
                    .any(|item| item.get("effort").and_then(Value::as_str) == Some(level))
            })
            .collect())
    };
    let available = levels(&current)?;
    let field = codex::EFFORT;
    let selected = doc
        .get(field)
        .map(|v| v.as_str().context("invalid effort"))
        .transpose()?;
    connected(selected.is_none_or(|v| available.contains(&v)))?;
    let effort = (!available.is_empty()).then(|| selected.unwrap_or_default().to_owned());
    let mut edits = Vec::new();
    if let Some((id, wanted)) = request {
        let menu = levels(id)?;
        if let Some(wanted) = wanted {
            connected(wanted.is_empty() || menu.contains(&wanted))?;
            if wanted.is_empty() {
                doc.remove(field);
            } else if Some(wanted) != selected {
                doc.insert(field.into(), wanted.into());
            }
            if id != current {
                doc.insert("model".into(), id.into());
            }
        } else if id != current {
            codex::select(&mut doc, id, &menu)?;
        }
        let updated = format!("{CODEX_MANAGED}{}", toml_config::render(original, &doc)?);
        if updated != source {
            edits.push(Edit {
                file,
                before: Some(source),
                updated,
            });
        }
    }
    Ok(Selection {
        model: current,
        effort,
        edits,
    })
}

pub(super) struct LauncherMenu {
    pub model: String,
    pub effort: Option<String>,
    pub models: Vec<String>,
    pub qwen_major: Option<u64>,
}

pub(super) fn launcher_menu(
    root: &Path,
    client: Client,
    file: &Path,
    source: String,
    url: &str,
    info: impl Fn(&str) -> Option<NativeProtocols>,
) -> Result<LauncherMenu> {
    if client == Client::Grok {
        let doc = toml_config::parse(&source)?;
        let menu = doc
            .get("model")
            .and_then(Value::as_object)
            .context("missing model menu")?
            .iter()
            .filter_map(|(key, row)| {
                let id = key.strip_prefix("crabforge/")?;
                let table = row.as_object()?;
                (grok::owned(table, id)
                    && table.get("base_url").and_then(Value::as_str) == Some(url))
                .then(|| id.to_owned())
            })
            .collect();
        let selection = grok_selection(file.to_owned(), source, doc, url, info, None)?;
        return Ok(LauncherMenu {
            model: selection.model,
            effort: Some(selection.effort.unwrap_or_default()),
            models: menu,
            qwen_major: None,
        });
    }
    let doc = jsonc::unique_document(&source)?;
    let (model, _) = qwen_selection(root, file, &source, &doc, url, None, &mut Vec::new())?;
    let modern = doc.pointer("/providers/crabforge").is_some();
    let (path, field) = if modern {
        ("/providers/crabforge/models", "model")
    } else {
        ("/modelProviders/openai", "id")
    };
    let menu = doc
        .pointer(path)
        .and_then(Value::as_array)
        .context("missing model menu")?
        .iter()
        .filter(|row| qwen_gateway_row(row, modern, url))
        .filter_map(|row| row.get(field).and_then(Value::as_str).map(str::to_owned))
        .collect();
    Ok(LauncherMenu {
        model,
        effort: None,
        models: menu,
        qwen_major: Some(u64::from(modern)),
    })
}

fn grok_selection(
    file: PathBuf,
    source: String,
    mut doc: Map,
    url: &str,
    info: impl Fn(&str) -> Option<NativeProtocols>,
    request: Option<(&str, Option<&str>)>,
) -> Result<Selection> {
    grok::check_defaults(&doc)?;
    let current = doc
        .get("models")
        .and_then(|v| v.get("default"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.strip_prefix("crabforge/"))
        .context("external model")?
        .to_owned();
    let levels = |id: &str| -> Result<Vec<&'static str>> {
        let table = doc
            .get("model")
            .and_then(|v| v.get(&format!("crabforge/{id}")))
            .and_then(|v| v.as_object())
            .context("missing model")?;
        connected(
            grok::owned(table, id) && table.get("base_url").and_then(|v| v.as_str()) == Some(url),
        )?;
        grok::levels(table, info(id).unwrap_or_default())
    };
    let available = levels(&current)?;
    let selected = doc["models"]
        .get(grok::EFFORT)
        .map(|v| v.as_str().context("invalid Grok effort"))
        .transpose()?;
    connected(selected.is_none_or(|v| available.contains(&v)))?;
    let effort = (!available.is_empty()).then(|| selected.unwrap_or_default().to_owned());
    let mut edits = Vec::new();
    if let Some((id, wanted)) = request {
        let menu = levels(id)?;
        grok::select(&mut doc, id, &menu, wanted, true)?;
        let updated = toml_config::render(&source, &doc)?;
        if updated != source {
            edits.push(Edit {
                file,
                before: Some(source),
                updated,
            });
        }
    }
    Ok(Selection {
        model: current,
        effort,
        edits,
    })
}

fn qwen_gateway_row(row: &Value, modern: bool, url: &str) -> bool {
    qwen::safe_row(row, modern)
        && (modern
            || row.get("baseUrl").and_then(Value::as_str) == Some(url)
                && row.get("envKey").and_then(Value::as_str) == Some(GATEWAY_KEY_ENV))
}

fn qwen_selection(
    root: &Path,
    file: &Path,
    source: &str,
    doc: &Value,
    url: &str,
    desired: Option<&str>,
    edits: &mut Vec<Edit>,
) -> Result<(String, Option<String>)> {
    qwen::check_defaults(doc)?;
    connected(
        doc.pointer("/security/auth/selectedType")
            .and_then(Value::as_str)
            == Some("openai"),
    )?;
    let selected = doc
        .pointer("/model/name")
        .and_then(Value::as_str)
        .context("missing name")?;
    let modern = doc.pointer("/providers/crabforge");
    let (current, rows, field) = if let Some(p) = modern {
        let id = selected
            .strip_prefix("crabforge/")
            .context("external model")?;
        connected(
            p.get("baseUrl").and_then(Value::as_str) == Some(url)
                && qwen::safe_provider(p)
                && p.get("model").and_then(Value::as_str) == Some(id)
                && doc.pointer("/model/baseUrl").is_none(),
        )?;
        (id, p.get("models"), "model")
    } else {
        connected(doc.pointer("/model/baseUrl").and_then(Value::as_str) == Some(url))?;
        (selected, doc.pointer("/modelProviders/openai"), "id")
    };
    let rows = rows.and_then(Value::as_array).context("missing menu")?;
    for id in std::iter::once(current).chain(desired) {
        let mut matches = rows
            .iter()
            .filter(|r| r.get(field).and_then(Value::as_str) == Some(id));
        let row = matches.next().context("missing model")?;
        connected(matches.next().is_none() && qwen_gateway_row(row, modern.is_some(), url))?;
    }
    let Some(id) = desired else {
        return Ok((current.into(), None));
    };
    let updated = if let Some(provider) = modern {
        // Qwen 1.x keeps the selected model inside the provider. Carry the
        // receipt forward only if the entire provider was still generated.
        let digest = hex::encode(Sha256::digest(file.as_os_str().as_encoded_bytes()));
        let receipt = native_settings::path(&root.join(format!("qwen-limits-{digest}.json")))?;
        if let Some(before) = native_settings::read(&receipt)? {
            let mut saved: BTreeMap<String, u32> =
                nextjson::from_str(&before).map_err(anyhow::Error::msg)?;
            if saved
                .remove(&format!("generated/{}", catalog_digest(provider)))
                .is_some()
            {
                let mut updated = provider.clone();
                updated
                    .as_object_mut()
                    .unwrap()
                    .insert("model".into(), json!(id));
                saved.insert(format!("generated/{}", catalog_digest(&updated)), 1);
                edits.push(Edit {
                    file: receipt,
                    before: Some(before),
                    updated: nextjson::to_string(&saved).map_err(anyhow::Error::msg)?,
                });
            }
        }
        let text = jsonc::set(source, &["providers", "crabforge"], "model", json!(id))?;
        jsonc::set(&text, &["model"], "name", json!(format!("crabforge/{id}")))?
    } else {
        jsonc::set(source, &["model"], "name", json!(id))?
    };
    Ok((current.into(), Some(updated)))
}

fn antigravity_selection(
    root: &Path,
    cfg: &Config,
    catalog: &Catalog,
    file: PathBuf,
    source: String,
    request: Option<(&str, Option<&str>)>,
) -> Result<Selection> {
    let gateway = gateway_root(cfg.listen, "antigravity");
    let home = file.ancestors().nth(3).context("missing home")?;
    let legacy = native_settings::path(&home.join(".antigravity/settings.json"))?;
    let older = native_settings::read(&legacy)?.context("missing legacy settings")?;
    let mut prior = None;
    let mut edits = Vec::new();
    let mut dynamic = Vec::new();
    for (path, text) in [(file, source), (legacy, older)] {
        let doc = jsonc::unique_document(&text)?;
        let state = antigravity::managed(&doc);
        let digest = hex::encode(Sha256::digest(path.as_os_str().as_encoded_bytes()));
        let receipt =
            native_settings::path(&root.join(format!("antigravity-catalog-{digest}.sha256")))?;
        connected(
            native_settings::read(&receipt)?.as_deref() == Some(&catalog_digest(&state))
                && doc.pointer("/gateway/enabled").and_then(Value::as_bool) == Some(true)
                && doc.pointer("/gateway/url").and_then(Value::as_str) == Some(&gateway),
        )?;
        let current = doc
            .pointer("/models/defaultModelId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if let Some((first, previous)) = &prior {
            connected(crate::json::equivalent(first, &state) && current == previous)?;
        } else {
            prior = Some((state, current.to_owned()));
        }
        let Some(rows) = doc.pointer("/models/list").and_then(Value::as_array) else {
            connected(
                doc.pointer("/models/listSource")
                    .and_then(Value::as_str)
                    .is_some_and(|url| {
                        url.starts_with(&format!("{gateway}/v1/models?format=antigravity"))
                    }),
            )?;
            dynamic.push((path, text));
            continue;
        };
        connected(
            current.is_empty()
                || rows
                    .iter()
                    .any(|row| row.get("modelId").and_then(Value::as_str) == Some(current)),
        )?;
        if let Some((id, wanted)) = request {
            // A pinned list can fit the bare model but lack space for the
            // expanded effort menu. Respect the exact entries in that list.
            let start = if wanted.is_none()
                && rows
                    .iter()
                    .any(|r| r.get("modelId").and_then(Value::as_str) == Some(id))
            {
                id.to_owned()
            } else {
                antigravity::start_model(cfg, catalog, id, wanted)?
            };
            connected(
                rows.iter()
                    .any(|row| row.get("modelId").and_then(Value::as_str) == Some(&start)),
            )?;
            if start != current {
                let updated = jsonc::set(&text, &["models"], "defaultModelId", json!(start))?;
                edits.push(Edit {
                    file: path,
                    before: Some(text),
                    updated,
                });
            }
        }
    }
    if !dynamic.is_empty()
        && let Some((id, wanted)) = request
    {
        antigravity::start_model(cfg, catalog, id, wanted)?;
        (_, edits) = antigravity::prepare(root, cfg, catalog, Some(id), wanted, None, None)?;
        connected(
            dynamic.len() == 2
                && dynamic.iter().all(|(path, text)| {
                    edits
                        .iter()
                        .any(|edit| edit.file == *path && edit.before.as_ref() == Some(text))
                }),
        )?;
    }
    let (_, current) = prior.context("missing selection")?;
    let (model, effort) = if !antigravity::reserved(cfg, catalog, &current)
        && let Some((id, level)) = current.rsplit_once(':')
        && config::effort::rank(level).is_some()
        && catalog.contains_key(id)
    {
        antigravity::start_model(cfg, catalog, id, Some(level))?;
        (id.to_owned(), Some(level.to_owned()))
    } else {
        (current, None)
    };
    Ok(Selection {
        model,
        effort,
        edits,
    })
}
