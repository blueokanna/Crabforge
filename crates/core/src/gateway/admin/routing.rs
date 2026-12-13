//! Apply edits to a private configuration snapshot under the settings lock.
use super::{
    Response, Result, StatusCode, config, ensure, failure, json, ok, strings, text, unknown,
    visibility,
};
use anyhow::Context;
use nextjson::Value;
use std::path::Path;

pub(super) fn list(cfg: &config::Config) -> Response {
    let resolved = cfg.resolved_groups();
    let private = visibility::private_groups(cfg, &resolved);
    let rows = resolved
        .ordered_names(&cfg.group_display_order)
        .into_iter()
        .filter(|id| !private.contains(*id))
        .map(|id| {
            json!({
                "id":id,"name":cfg.group_labels.get(id).unwrap_or(id),
                "members":resolved.display_members(cfg,id),"routing":cfg.group_strategy(id),
                "tiers":cfg.group_tiers.get(id),
                "disabled":cfg.disabled_groups.contains(id),"auto":!cfg.groups.contains_key(id),
                "template":cfg.group_templates.get(id).map(|v|v.kind.as_str())
            })
        })
        .collect();
    ok(Value::Array(rows))
}

pub(super) fn edit(root: &Path, action: &str, body: Value) -> Result<Response> {
    let current = config::load(root)?;
    let mut cfg = current.clone();
    let private = visibility::private_groups(&current, &current.resolved_groups());
    let visible = |id: String| -> Result<String> {
        ensure!(!private.contains(&id), "unknown group");
        Ok(id)
    };
    let group =
        |cfg: &config::Config| -> Result<String> { visible(cfg.group_name(text(&body, "id")?)) };
    let response = match action {
        "tier" => {
            ensure!(
                body.as_object()
                    .context("expected group tier fields")?
                    .keys()
                    .all(|key| matches!(key, "id" | "tier" | "member")),
                "unexpected group tier field"
            );
            let id = group(&cfg)?;
            let member = body
                .get("member")
                .map(|_| text(&body, "member"))
                .transpose()?;
            let tier: Option<String> =
                nextjson::from_value(body.get("tier").context("missing tier")?.clone())
                    .map_err(anyhow::Error::msg)?;
            cfg.set_group_tier(&id, member, tier.as_deref())?;
            cfg.group_definition(&id)?
        }
        "template" => {
            ensure!(
                body.as_object()
                    .context("expected template fields")?
                    .iter()
                    .all(|(k, _)| matches!(k, "kind" | "name")),
                "unexpected template field"
            );
            let name = body
                .get("name")
                .map(|v| v.as_str().context("invalid group name"))
                .transpose()?
                .unwrap_or_default();
            let id = cfg.add_scoped_template(text(&body, "kind")?, name, true)?;
            cfg.group_definition(&id)?
        }
        "defaults" => {
            let mut fields = body.as_object().context("expected defaults")?.clone();
            for (name, target) in [
                ("firstToken", &mut cfg.default_group_first_content),
                ("patience", &mut cfg.default_group_patience),
                ("classifyTimeout", &mut cfg.classify_timeout),
            ] {
                if let Some(value) = fields.remove(name) {
                    *target = nextjson::from_value(value).map_err(anyhow::Error::msg)?;
                }
            }
            ensure!(fields.is_empty(), "unknown routing default");
            json!({"firstToken":cfg.default_group_first_content,"patience":cfg.default_group_patience,"classifyTimeout":cfg.classify_timeout})
        }
        "refind" => {
            let id = group(&cfg)?;
            ensure!(
                id.starts_with("auto-") && cfg.groups.contains_key(&id),
                "not an edited automatic group"
            );
            cfg.remove_group(&id)?;
            cfg.hidden_auto_groups.remove(&id);
            cfg.group_definition(&id)?
        }
        "create" | "update" | "save" => {
            let id = if body.get("id").is_some() {
                group(&cfg)?
            } else {
                visible(text(&body, "name")?.to_owned())?
            };
            let create = action == "create"
                || (action == "save"
                    && body.get("from").is_none()
                    && !cfg.groups.contains_key(&id));
            if let Some(from) = body.get("from") {
                ensure!(!create, "cannot rename on creation");
                let from = visible(cfg.group_name(from.as_str().context("invalid group name")?))?;
                cfg = cfg.renamed_group(&from, &id)?;
            }
            if create
                && (cfg.resolved_groups().members.contains_key(&id)
                    || cfg.former_groups.contains_key(&id)
                    || cfg.hidden_auto_groups.contains(&id))
            {
                return Ok(failure(StatusCode::CONFLICT, "group ID in use"));
            }
            cfg.edit_group(&id, body, create)?;
            cfg.group_definition(&id)?
        }
        "delete" => {
            let ids = if body.get("ids").is_some() {
                ensure!(body.get("id").is_none(), "use id or ids");
                strings(&body, "ids")?
            } else {
                vec![group(&cfg)?]
            };
            ensure!(!ids.is_empty(), "expected a group");
            for name in &ids {
                let id = visible(cfg.group_name(name))?;
                cfg.remove_group(&id)?;
            }
            json!({"removed":ids})
        }
        "switch" => {
            let id = group(&cfg)?;
            ensure!(cfg.groups.contains_key(&id), "unknown group");
            if body
                .get("on")
                .and_then(Value::as_bool)
                .context("expected on")?
            {
                cfg.disabled_groups.remove(&id);
            } else {
                cfg.disabled_groups.insert(id.clone());
            }
            cfg.group_definition(&id)?
        }
        "copy" => {
            let (updated, id) = cfg.copied_group(&group(&cfg)?, text(&body, "name")?)?;
            cfg = updated;
            cfg.group_definition(&id)?
        }
        "pick" => {
            let id = group(&cfg)?;
            cfg.pick_member(&id, text(&body, "member")?)?;
            cfg.group_definition(&id)?
        }
        "arrange" => {
            let resolved = cfg.resolved_groups();
            ensure!(body.get("ids").is_some(), "missing group IDs");
            let requested = strings(&body, "ids")?
                .iter()
                .map(|reference| cfg.group_name(reference))
                .collect::<Vec<_>>();
            let mut ids = resolved
                .ordered_names(&cfg.group_display_order)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            visibility::arrange(&mut ids, &requested, |id| {
                (!private.contains(id)).then_some(id.as_str())
            })?;
            cfg.group_display_order = ids;
            json!({"ids":cfg.group_display_order.iter().filter(|id| !private.contains(*id)).collect::<Vec<_>>()})
        }
        "share" => {
            return Ok(ok(
                nextjson::from_str(&cfg.share_group(&group(&cfg)?)?).map_err(anyhow::Error::msg)?
            ));
        }
        "import" => {
            let replace = body
                .get("replace")
                .map(|value| value.as_bool().context("invalid replace flag"))
                .transpose()?
                .unwrap_or(false);
            let (updated, report) = cfg.import_group(text(&body, "text")?, replace)?;
            cfg = updated;
            json!(report)
        }
        "show" => {
            let id = group(&cfg)?;
            ensure!(cfg.hidden_auto_groups.remove(&id), "unknown hidden group");
            json!({"id":id})
        }
        _ => return Ok(unknown()),
    };
    let checked = config::Config::parse(&cfg.to_json()?)?;
    // Imports can map an unfamiliar model to a local equivalent. Check both
    // the old destination and the fully expanded result before publishing.
    if let Some(id) = response.get("id").and_then(Value::as_str) {
        ensure!(
            !private.contains(id)
                && !visibility::private_groups(&checked, &checked.resolved_groups()).contains(id),
            "unknown group"
        );
    }
    crate::gateway::keys::before_edit(root, &current, &checked)?;
    config::write_settings(root, &checked)?;
    Ok(ok(response))
}
