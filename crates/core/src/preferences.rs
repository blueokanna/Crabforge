//! Typed gateway preferences shared by local settings tools and backup sync.
use crate::{
    client_setup,
    config::{self, Config},
    gateway,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};

pub(crate) struct Field {
    pub key: &'static str,
    pub kind: &'static str,
    pub description: &'static str,
    pub read: fn(&Config) -> Value,
    pub write: Option<fn(&mut Config, &Value) -> Result<()>>,
}

macro_rules! editable {
    ($key:literal, $field:ident, $kind:literal, $description:literal) => {
        Field {
            key: $key,
            kind: $kind,
            description: $description,
            read: |cfg| json!(cfg.$field),
            write: Some(|cfg, value| {
                cfg.$field = if value.is_null() {
                    Config::default().$field
                } else {
                    nextjson::from_value(value.clone()).map_err(anyhow::Error::msg)?
                };
                Ok(())
            }),
        }
    };
}

pub(crate) const FIELDS: &[Field] = &[
    editable!(
        "vision",
        vision,
        "string",
        "Image recognition route from list_models, auto or off"
    ),
    editable!(
        "imageGen",
        image_gen,
        "string",
        "Image generator or group, auto, or off to disable both generation tools"
    ),
    editable!(
        "videoGen",
        video_gen,
        "string",
        "Video generator or group, auto or off"
    ),
    editable!(
        "searcher",
        web_search,
        "string",
        "Web search route, provider, search API plan, auto or off"
    ),
    editable!(
        "searcherThen",
        searcher_then,
        "list of strings",
        "Up to eight distinct alternative providers or models in priority order"
    ),
    editable!(
        "searchApiPlan",
        search_api_plan,
        "string",
        "Search services joined with + for parallel queries and commas for fallback"
    ),
    editable!(
        "searchFirst",
        search_first,
        "string",
        "First backend for a mixed web search plan"
    ),
    editable!(
        "searchCount",
        search_count,
        "number",
        "Requested search results, from 1 to 20"
    ),
    editable!(
        "groupFirstToken",
        default_group_first_content,
        "number",
        "Default wait for group content in seconds, 0 to wait without a deadline"
    ),
    editable!(
        "groupPatience",
        default_group_patience,
        "number",
        "Default retry wait for busy groups in seconds, -1 to disable, 0 for the default, up to 240"
    ),
    editable!(
        "classifyTimeout",
        classify_timeout,
        "number",
        "Classifier timeout in seconds, 0 for the default, up to 60"
    ),
    Field {
        key: "searchAll",
        kind: "boolean",
        description: "Use managed search for eligible client requests",
        read: |c| json!(c.search_all),
        write: None,
    },
    Field {
        key: "mcpRouter",
        kind: "boolean",
        description: "HTTP MCP router",
        read: |c| json!(c.mcp_router),
        write: None,
    },
    Field {
        key: "mcpAllTools",
        kind: "boolean",
        description: "Show every permitted tool in agent hubs",
        read: |c| json!(c.mcp_all_tools),
        write: None,
    },
    Field {
        key: "shareLan",
        kind: "boolean",
        description: "LAN access",
        read: |c| json!(c.share_lan),
        write: None,
    },
    Field {
        key: "redactRequests",
        kind: "boolean",
        description: "Mask request secrets",
        read: |c| json!(c.redact_requests),
        write: None,
    },
    Field {
        key: "restoreRedactions",
        kind: "boolean",
        description: "Restore masked values in replies",
        read: |c| json!(c.restore_redactions),
        write: None,
    },
    Field {
        key: "usageHistory",
        kind: "boolean",
        description: "Store local usage history",
        read: |c| json!(c.usage_history),
        write: None,
    },
];

pub(crate) fn field(key: &str) -> Result<&'static Field> {
    FIELDS
        .iter()
        .find(|f| f.key == key)
        .context("unknown field")
}

/// Validate the whole edit before changing any persistent state. Capability
/// checks use the original catalog so a relay override cannot authorize itself.
pub(crate) fn edit<'a>(
    mut cfg: Config,
    changes: impl IntoIterator<Item = (&'a str, &'a Value)>,
) -> Result<Config> {
    let mut vision = false;
    let mut searcher = false;
    let mut alternatives = false;
    let mut generation = None;
    for (key, value) in changes {
        let field = field(key)?;
        match key {
            "vision" => vision = true,
            "searcher" => searcher = true,
            "searcherThen" => alternatives = true,
            "imageGen" | "videoGen" => {
                if let Some(id) = value
                    .as_str()
                    .filter(|id| !matches!(*id, "" | "off" | "auto"))
                {
                    if generation.is_none() {
                        generation = Some(gateway::generation_models(&cfg)?);
                    }
                    let (images, videos) = generation.as_ref().unwrap();
                    let choices = if key == "imageGen" { images } else { videos };
                    ensure!(
                        choices.iter().any(|name| name == id),
                        "unavailable generation route for {key}"
                    );
                }
            }
            _ => (),
        }
        field.write.context("read-only")?(&mut cfg, value)?;
    }
    cfg.validate()?;
    if vision || searcher || alternatives {
        let models = client_setup::available_models(&cfg)?;
        let providers = std::cell::OnceCell::new();
        let known = |id: &String| {
            models.contains(id)
                || config::search_provider(id).is_some_and(|p| {
                    providers
                        .get_or_init(|| gateway::search_providers(&cfg))
                        .iter()
                        .any(|id| id == p)
                })
        };
        let automatic = |id: &str| matches!(id, "" | "auto" | "off");
        ensure!(
            !vision || automatic(&cfg.vision) || models.contains(&cfg.vision),
            "unavailable vision route"
        );
        ensure!(
            !searcher
                || automatic(&cfg.web_search)
                || config::search_plan(&cfg.web_search).is_some()
                || known(&cfg.web_search),
            "unavailable search route"
        );
        ensure!(
            !alternatives || cfg.searcher_then.iter().all(known),
            "unavailable alternative search route"
        );
    }
    Ok(cfg)
}
