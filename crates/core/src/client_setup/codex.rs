//! Standalone web.run keeps the regular Responses wire format. Codex checks
//! the presence of its actor header before offering this client tool. Use a
//! local capability marker, never an account token or the gateway key.
use super::{GATEWAY_KEY_ENV, codex_home};
use crate::{
    native_settings,
    toml_config::{self, table},
};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{Map, Value};

const ACTOR: &str = "x-openai-actor-authorization";
const MARKER: &str = "crabforge-web-run";
pub(super) const EFFORT: &str = "model_reasoning_effort";

// Codex merges nested provider tables across config.toml, -p and -c. Even an
// inline replacement table inherits extra request headers from the base file.
fn check_base(root: &str) -> Result<()> {
    let file = native_settings::path(&codex_home()?.join("config.toml"))?;
    let Some(source) = native_settings::read(&file)? else {
        return Ok(());
    };
    let doc = toml_config::parse(&source)
        .map_err(|_| anyhow::anyhow!("cannot validate Codex config.toml"))?;
    let Some(provider) = doc.get("model_providers").and_then(|p| p.get("crabforge")) else {
        return Ok(());
    };
    // The portal's optional model catalog is safe only on this same gateway.
    let catalog = format!("{}/v1/codex/models", root.trim_end_matches("/agent/codex"));
    ensure!(
        provider
            .as_object()
            .is_some_and(|fields| fields.iter().all(|(key, value)| match key {
                "auth" | "experimental_bearer_token" => false,
                "requires_openai_auth" => value.as_bool() == Some(false),
                "env_key" => value.as_str() == Some(GATEWAY_KEY_ENV),
                "model_catalog_url" => value.as_str() == Some(catalog.as_str()),
                "http_headers" | "env_http_headers" | "query_params" =>
                    value.as_object().is_some_and(|table| table.is_empty()),
                _ => true,
            })),
        "model_providers.crabforge in Codex config.toml conflicts with gateway authentication"
    );
    Ok(())
}

// A failed response may already have consumed a turn. Only the gateway has
// enough information to decide whether another upstream attempt is safe.
fn transport(root: &str) -> [(&'static str, Value); 5] {
    [
        ("base_url", format!("{root}/v1").into()),
        ("requires_openai_auth", false.into()),
        ("supports_websockets", false.into()),
        ("request_max_retries", 0.into()),
        ("stream_max_retries", 0.into()),
    ]
}

pub(super) fn configure_profile(doc: &mut Map, root: &str) -> Result<()> {
    check_base(root)?;
    let provider = table(table(doc, "model_providers")?, "crabforge")?;
    for (name, value) in transport(root) {
        provider.insert(name.into(), value);
    }
    Ok(())
}

pub fn configure_codex_gateway(command: &mut std::process::Command, root: &str) -> Result<()> {
    check_base(root)?;
    command.args(["-c", "model_provider=\"crabforge\""]);
    let identity = [
        ("name", Value::from("Crabforge")),
        ("wire_api", "responses".into()),
        ("env_key", GATEWAY_KEY_ENV.into()),
    ];
    for (name, value) in identity.into_iter().chain(transport(root)) {
        command.args(["-c", &format!("model_providers.crabforge.{name}={value}")]);
    }
    Ok(())
}

pub(super) fn gateway_endpoint(doc: &Map) -> Result<&str> {
    let provider = doc
        .get("model_providers")
        .and_then(|p| p.get("crabforge"))
        .context("missing Codex provider")?;
    let setting = |key: &str| provider.get(key).and_then(|v| v.as_str());
    ensure!(
        doc.get("model_provider").and_then(|v| v.as_str()) == Some("crabforge")
            && setting("wire_api") == Some("responses")
            && setting("env_key") == Some(super::GATEWAY_KEY_ENV)
            && provider
                .get("requires_openai_auth")
                .is_none_or(|v| v.as_bool() == Some(false))
            && [
                "experimental_bearer_token",
                "auth",
                "model_catalog_url",
                "query_params"
            ]
            .iter()
            .all(|field| provider.get(field).is_none()),
        "this Codex profile uses custom provider settings"
    );
    for table in ["http_headers", "env_http_headers"] {
        if let Some(headers) = provider.get(table) {
            for (name, item) in headers.as_object().context("invalid Codex headers")?.iter() {
                ensure!(
                    ![
                        "authorization",
                        "proxy-authorization",
                        "x-api-key",
                        "x-goog-api-key",
                        "host",
                        "cookie"
                    ]
                    .iter()
                    .any(|header| name.eq_ignore_ascii_case(header)),
                    "this Codex profile supplies separate credentials"
                );
                ensure!(
                    !name.eq_ignore_ascii_case(ACTOR)
                        || (table == "http_headers"
                            && name == ACTOR
                            && item.as_str() == Some(MARKER)),
                    "this Codex profile has a custom actor header"
                );
            }
        }
    }
    setting("base_url").context("missing Codex gateway address")
}

// Carry an explicit preference across model changes only when the new
// model has an effort menu. Leave the client's default implicit otherwise.
pub(super) fn select(doc: &mut Map, model: &str, levels: &[&str]) -> Result<()> {
    if let Some(value) = doc.get(EFFORT) {
        let current = value.as_str().context("invalid Codex reasoning effort")?;
        if !levels.contains(&current) {
            ensure!(
                crate::config::effort::rank(current).is_some(),
                "unknown Codex reasoning effort"
            );
            if let Some(level) = crate::config::effort::fitted(current, levels.iter().copied())
                .or_else(|| levels.first().copied())
            {
                doc.insert(EFFORT.into(), level.into());
            } else {
                doc.remove(EFFORT);
            }
        }
    }
    doc.insert("model".into(), model.into());
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodexWebRun {
    Live,
    Cached,
    Off,
}

impl std::str::FromStr for CodexWebRun {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Ok(match s {
            "live" => Self::Live,
            "cached" => Self::Cached,
            "off" => Self::Off,
            _ => bail!("expected live, cached or off"),
        })
    }
}

impl CodexWebRun {
    pub(crate) fn mode(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Cached => "cached",
            Self::Off => "disabled",
        }
    }

    pub fn configure(self, command: &mut std::process::Command) {
        command.args(["-c", &format!("web_search=\"{}\"", self.mode())]);
        if self != Self::Off {
            command.args([
                "-c",
                "features.standalone_web_search=true",
                "-c",
                "features.image_generation=false",
                "-c",
                &format!("model_providers.crabforge.http_headers.{ACTOR}=\"{MARKER}\""),
            ]);
        }
    }

    pub(super) fn apply(self, doc: &mut Map) -> Result<()> {
        let enabled = self != Self::Off;
        let provider = table(table(doc, "model_providers")?, "crabforge")?;
        if enabled {
            table(provider, "http_headers")?.insert(ACTOR.into(), MARKER.into());
        } else if let Some(headers) = provider
            .get_mut("http_headers")
            .and_then(|v| v.as_object_mut())
            && headers.remove(ACTOR).is_some()
            && headers.is_empty()
        {
            provider.remove("http_headers");
        }
        doc.insert("web_search".into(), self.mode().into());
        let features = table(doc, "features")?;
        features.insert("standalone_web_search".into(), enabled.into());
        // The actor header also unlocks an unrelated image endpoint in Codex.
        if enabled && !features.contains_key("image_generation") {
            features.insert("image_generation".into(), false.into());
        }
        Ok(())
    }
}
