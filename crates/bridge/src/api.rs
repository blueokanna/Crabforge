use anyhow::{Context, Result, ensure};
use crabforge_core::{
    agents::DesktopClient,
    config::{self, AccountSubscription},
    peer,
    service::Service,
};
use nextjson::{NsonDeserialize, NsonSerialize, json};
use std::sync::{Arc, LazyLock};
use tokio::sync::{Mutex, Notify, oneshot};

static SERVER: LazyLock<Mutex<Option<Service>>> = LazyLock::new(|| Mutex::new(None));
static WEB_BROWSERS: LazyLock<Arc<crabforge_core::webchat::Browsers>> = LazyLock::new(Arc::default);
static LOGIN: Mutex<Option<crabforge_core::webchat::Login>> = Mutex::const_new(None);
static SUBSCRIPTION_LOGIN: Mutex<Option<SubscriptionLogin>> = Mutex::const_new(None);
static ANTIGRAVITY_LOGIN: Mutex<Option<tokio::task::JoinHandle<Result<()>>>> =
    Mutex::const_new(None);
static PLUGIN_LOGIN: Mutex<Option<Arc<Notify>>> = Mutex::const_new(None);
static MCP_LOGIN: Mutex<Option<(String, Arc<Notify>)>> = Mutex::const_new(None);

struct SubscriptionLogin {
    authorization: crabforge_core::codex_subscription::Authorization,
    cancel: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<Result<()>>,
}

fn decode<'a, T: NsonDeserialize<'a>>(text: &'a str) -> Result<T> {
    nextjson::from_str(text).map_err(anyhow::Error::msg)
}

fn encode<T: NsonSerialize>(value: &T) -> Result<String> {
    nextjson::to_string(value).map_err(anyhow::Error::msg)
}

pub fn open_web_site(site: String) -> Result<()> {
    config::open_web(&site)
}

pub async fn web_login(site: String, switch_account: bool) -> Result<()> {
    let mut login = LOGIN.lock().await;
    ensure!(login.is_none(), "a sign-in window is already open");
    let site = crabforge_core::webchat::Site::from_name(&site)?;
    let root = config::data_dir()?;
    *login = Some(if switch_account {
        WEB_BROWSERS.switch_account(&root, site).await?
    } else {
        WEB_BROWSERS.open_login(&root, site).await?
    });
    Ok(())
}

pub async fn web_login_state(site: String) -> Result<bool> {
    let site = crabforge_core::webchat::Site::from_name(&site)?;
    WEB_BROWSERS.login_state(&config::data_dir()?, site).await
}

pub async fn web_sign_out(site: String) -> Result<()> {
    let login = LOGIN.lock().await;
    ensure!(login.is_none(), "finish or cancel the open sign-in window");
    let site = crabforge_core::webchat::Site::from_name(&site)?;
    WEB_BROWSERS.sign_out(&config::data_dir()?, site).await
}

pub async fn finish_web_login(verify: bool) -> Result<Option<String>> {
    let mut login = LOGIN.lock().await;
    ensure!(
        !verify || login.is_some(),
        "no web sign-in window is open; cancel and start sign-in again"
    );
    let mut warning = if verify {
        login
            .as_mut()
            .expect("open login")
            .verify(&config::data_dir()?)
            .await?
    } else {
        None
    };
    if let Some(browser) = login.take() {
        if verify {
            if let Err(error) = browser.finish().await {
                warning = Some(format!("{error:#}"));
            }
        } else {
            browser.close().await;
        }
        if verify && let Err(error) = reload_running_model_catalog().await {
            return Ok(Some(format!("{error:#}")));
        }
    }
    Ok(warning)
}

pub async fn connect_chatgpt(device_code: bool) -> Result<String> {
    use crabforge_core::codex_subscription::{self, Connection};
    let mut login = SUBSCRIPTION_LOGIN.lock().await;
    if login.is_some() {
        return chatgpt_login_result(&mut login).await;
    }
    match codex_subscription::connect(&config::data_dir()?, device_code).await? {
        Connection::Ready(catalog) => {
            complete_subscription(AccountSubscription::Codex, catalog).await?;
            Ok("{}".to_owned())
        }
        Connection::Authorize(authorization, pending) => {
            let response = chatgpt_authorization(&authorization)?;
            let (cancel, cancelled) = oneshot::channel();
            let task = tokio::spawn(async {
                if let Some(catalog) = pending.finish(cancelled).await? {
                    complete_subscription(AccountSubscription::Codex, catalog).await?;
                }
                Ok(())
            });
            *login = Some(SubscriptionLogin {
                authorization,
                cancel,
                task,
            });
            Ok(response)
        }
    }
}

pub async fn local_chatgpt_status() -> Result<String> {
    encode(&crabforge_core::codex_subscription::local_status(&config::data_dir()?).await?)
}

pub async fn use_local_chatgpt() -> Result<()> {
    let login = SUBSCRIPTION_LOGIN.lock().await;
    ensure!(login.is_none(), "a ChatGPT sign-in is in progress");
    crabforge_core::codex_subscription::link_local(&config::data_dir()?).await?;
    reload_running_model_catalog().await
}

pub async fn desktop_client_executable(client: String) -> Result<Option<String>> {
    // PATH and npm launcher checks can touch slow or disconnected drives.
    // Keep the async workers available for the running gateway.
    tokio::task::spawn_blocking(
        move || match crabforge_core::agents::gateway_command(&client) {
            Ok(command) => Ok(Some(command.get_program().to_string_lossy().into_owned())),
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        },
    )
    .await?
}

pub fn open_client_installation(client: String) -> Result<()> {
    DesktopClient::from_id(&client)
        .context("unknown desktop client")?
        .open_installation()
}

pub async fn poll_chatgpt_login() -> Result<String> {
    let mut login = SUBSCRIPTION_LOGIN.lock().await;
    if login.is_none() {
        return Ok(r#"{"idle":true}"#.to_owned());
    }
    chatgpt_login_result(&mut login).await
}

pub async fn open_chatgpt_login() -> Result<()> {
    let login = SUBSCRIPTION_LOGIN.lock().await;
    let pending = login
        .as_ref()
        .context("no ChatGPT authorization in progress")?;
    pending.authorization.open()
}

fn chatgpt_authorization(
    auth: &crabforge_core::codex_subscription::Authorization,
) -> Result<String> {
    if auth.code.is_some() {
        encode(auth)
    } else {
        Ok(r#"{"browser":true}"#.to_owned())
    }
}

async fn chatgpt_login_result(login: &mut Option<SubscriptionLogin>) -> Result<String> {
    let pending = login
        .as_mut()
        .context("no ChatGPT authorization in progress")?;
    if !pending.task.is_finished() {
        return chatgpt_authorization(&pending.authorization);
    }
    let pending = login.take().expect("completed login");
    pending.task.await??;
    Ok("{}".to_owned())
}

async fn complete_subscription(
    account: AccountSubscription,
    catalog: crabforge_core::catalog::ModelCatalog,
) -> Result<()> {
    crabforge_core::catalog::sync_subscription_models(&config::data_dir()?, account, catalog)?;
    reload_running_model_catalog().await
}

pub async fn cancel_chatgpt_login() {
    let mut login = SUBSCRIPTION_LOGIN.lock().await;
    cancel_pending_chatgpt(&mut login).await;
}

async fn cancel_pending_chatgpt(login: &mut Option<SubscriptionLogin>) {
    if let Some(pending) = login.take() {
        let _ = pending.cancel.send(());
        let _ = pending.task.await;
    }
}

pub async fn disconnect_chatgpt() -> Result<()> {
    let mut login = SUBSCRIPTION_LOGIN.lock().await;
    cancel_pending_chatgpt(&mut login).await;
    if let Some(service) = SERVER.lock().await.as_ref() {
        return service
            .sign_out_subscription(AccountSubscription::Codex)
            .await;
    }
    crabforge_core::codex_subscription::logout(&config::data_dir()?).await
}

pub async fn connect_antigravity() -> Result<()> {
    let mut login = ANTIGRAVITY_LOGIN.lock().await;
    if login.is_none() {
        let root = config::data_dir()?;
        *login = Some(tokio::spawn(async move {
            let catalog = crabforge_core::antigravity_subscription::models(&root, true).await?;
            complete_subscription(AccountSubscription::Antigravity, catalog).await
        }));
    }
    Ok(())
}

pub async fn poll_antigravity_login() -> Result<bool> {
    let mut login = ANTIGRAVITY_LOGIN.lock().await;
    let task = login
        .as_ref()
        .context("no Antigravity authorization in progress")?;
    if !task.is_finished() {
        return Ok(false);
    }
    login.take().expect("completed Antigravity login").await??;
    Ok(true)
}

pub async fn cancel_antigravity_login() {
    let mut login = ANTIGRAVITY_LOGIN.lock().await;
    cancel_pending_antigravity(&mut login).await;
}

async fn cancel_pending_antigravity(login: &mut Option<tokio::task::JoinHandle<Result<()>>>) {
    if let Some(task) = login.take() {
        task.abort();
        let _ = task.await;
    }
}

pub async fn disconnect_antigravity() -> Result<()> {
    let mut login = ANTIGRAVITY_LOGIN.lock().await;
    cancel_pending_antigravity(&mut login).await;
    if let Some(service) = SERVER.lock().await.as_ref() {
        return service
            .sign_out_subscription(AccountSubscription::Antigravity)
            .await;
    }
    crabforge_core::antigravity_subscription::logout(&config::data_dir()?).await
}

pub fn open_plan_console(preset: String) -> Result<()> {
    config::open_plan_console(&preset)
}

struct Tunnel {
    address: std::net::SocketAddr,
    task: tokio::task::JoinHandle<Result<()>>,
}
static TUNNEL: Mutex<Option<Tunnel>> = Mutex::const_new(None);

pub async fn connect_peer(
    remote: String,
    listen: String,
    relay_fallback: Option<String>,
) -> Result<()> {
    let mut tunnel = TUNNEL.lock().await;
    ensure!(
        tunnel.as_ref().is_none_or(|t| t.task.is_finished()),
        "a P2P tunnel is already open"
    );
    let key = peer::identity(&config::data_dir()?)?;
    let (address, task) =
        peer::tunnel_with_relay(key, &remote, relay_fallback.as_deref(), listen.parse()?).await?;
    *tunnel = Some(Tunnel { address, task });
    Ok(())
}

pub async fn disconnect_peer() {
    let mut guard = TUNNEL.lock().await;
    if let Some(tunnel) = guard.take() {
        tunnel.task.abort();
        let _ = tunnel.task.await;
    }
}

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_backtrace();
}

pub fn configuration() -> Result<String> {
    config::snapshot(&config::data_dir()?)
}

pub async fn import_offline_model(provider: String, model: String, file: String) -> Result<()> {
    let server = SERVER.lock().await;
    ensure!(
        server.is_none(),
        "stop the gateway before importing a local model"
    );
    tokio::task::spawn_blocking(move || {
        crabforge_core::offline::import(
            &config::data_dir()?,
            &provider,
            &model,
            std::path::Path::new(&file),
        )
    })
    .await?
}

#[flutter_rust_bridge::frb(opaque)]
pub struct LocalAgentSession {
    session: Mutex<crabforge_core::offline_agent::Session>,
    cancel: std::sync::Mutex<Option<oneshot::Sender<()>>>,
}

pub async fn open_local_agent(
    model: String,
    workspace: Option<String>,
    skills: Vec<String>,
    web_model: Option<String>,
) -> Result<LocalAgentSession> {
    let session = tokio::task::spawn_blocking(move || {
        crabforge_core::offline_agent::Session::open_configured(
            &config::data_dir()?,
            &model,
            workspace.as_deref().map(std::path::Path::new),
            &skills,
            web_model.as_deref(),
            WEB_BROWSERS.clone(),
        )
    })
    .await??;
    Ok(LocalAgentSession {
        session: Mutex::new(session),
        cancel: Default::default(),
    })
}

impl LocalAgentSession {
    pub async fn ask(&self, prompt: String) -> Result<Option<String>> {
        let mut session = self
            .session
            .try_lock()
            .context("a turn is already running")?;
        let (stop, stopped) = oneshot::channel();
        *self.cancel.lock().unwrap() = Some(stop);
        let reply = tokio::select! {
            biased;
            _ = stopped => Ok(None),
            reply = session.ask(&prompt) => reply.and_then(|reply| encode(&reply)).map(Some),
        };
        self.cancel.lock().unwrap().take();
        reply
    }

    pub fn cancel(&self) {
        if let Some(cancel) = self.cancel.lock().unwrap().take() {
            let _ = cancel.send(());
        }
    }
}

pub async fn rename_provider(previous: String, from: String, to: String) -> Result<()> {
    let result = config::rename_provider(&config::data_dir()?, &previous, &from, &to);
    let reload = reload_running_model_catalog().await;
    result.and(reload)
}

pub fn catalog_price(configuration: String, id: String) -> Result<String> {
    let cfg = config::Config::parse(&configuration)?;
    let quote = id.split_once('/').and_then(|(name, model)| {
        let p = cfg.providers.iter().find(|p| p.id == name)?;
        cfg.catalog_price(p, model)
    });
    encode(&quote.map(|q| json!({"prices":q.prices,"tiers":q.tiers,"source":q.source})))
}

pub fn model_settings(configuration: String, id: String) -> Result<String> {
    let mut cfg = config::Config::parse(&configuration)?;
    let (provider, model) = id.split_once('/').context("expected provider/model")?;
    let p = cfg
        .providers
        .iter_mut()
        .find(|p| p.id == provider)
        .context("unknown provider")?;
    let context = p.contexts.remove(model);
    let output = p.outputs.remove(model);
    let (inherited_context, inherited_output) = p.token_limits(model);
    let wire = p.upstream_names.remove(model);
    let inherited_wire = p
        .supports_wire_names()
        .then(|| p.wire_name(model).into_owned());
    let credits = p
        .catalog_specs
        .get(model)
        .and_then(|s| s.credits.as_deref())
        .copied();
    let source = model.rsplit('/').next().unwrap_or(model);
    let original_id = p
        .supports_model_ids()
        .then(|| p.original_id(model).to_owned());
    let limit = |p: &config::Provider| {
        let speed = p.max_tier(model)?;
        Some(if p.has_priority(model, Some(speed)) {
            speed.id()
        } else {
            "ultrafast-only"
        })
    };
    let active_tier_limit = (model != "*").then(|| limit(p)).flatten();
    let api = p.model_apis.remove(model);
    let fast_offered = p.fast_offered.remove(model);
    let offerable = model != "*" && p.can_offer_fast();
    let choices = p.api_choices();
    let mut tier_limits = nextjson::Map::new();
    let mut offer_apis = Vec::new();
    if model != "*" {
        for choice in std::iter::once(None).chain(choices.iter().copied().map(Some)) {
            let key = if let Some(choice) = choice {
                p.model_apis.insert(model.into(), choice);
                nextjson::to_value(&choice)
                    .map_err(anyhow::Error::msg)?
                    .as_str()
                    .context("invalid API")?
                    .to_owned()
            } else {
                "auto".to_owned()
            };
            let speed = limit(p);
            if offerable && matches!(speed, None | Some("ultrafast-only")) {
                p.fast_offered.insert(model.into());
                if p.supports_tier(model, config::ModelTier::Priority) {
                    offer_apis.push(key.clone());
                }
                p.fast_offered.remove(model);
            }
            if let Some(speed) = speed {
                tier_limits.insert(key, speed.into());
            }
        }
    }
    let agent_tiers = cfg
        .agent_tiers
        .iter()
        .filter_map(|(agent, entries)| Some((agent, entries.get(&id)?)))
        .collect::<std::collections::BTreeMap<_, _>>();
    encode(
        &json!({"context":context,"output":output,"inherited_context":inherited_context,"inherited_output":inherited_output,
                  "source":source,"alias":cfg.usage_alias(source),"wire":wire,"inherited_wire":inherited_wire,"credits":credits,
                  "original_id":original_id,"api":api,"api_choices":choices,"tier":cfg.model_tiers.get(&id),
                  "tier_limits":tier_limits,"active_tier_limit":active_tier_limit,"agent_tiers":agent_tiers,"offerable":offerable,"offer_apis":offer_apis,"fast_offered":fast_offered}),
    )
}

pub struct ModelEdit {
    pub context: Option<u32>,
    pub output: Option<u32>,
    pub alias: Option<String>,
    pub wire: Option<String>,
    pub listed_id: Option<String>,
    pub api: Option<String>,
    pub tier: Option<String>,
    pub fast_offered: Option<bool>,
    pub agent_tiers: Option<std::collections::HashMap<String, String>>,
}

pub fn changed_model_settings(
    configuration: String,
    id: String,
    edit: ModelEdit,
) -> Result<String> {
    let ModelEdit {
        context,
        output,
        alias,
        wire,
        listed_id,
        api,
        tier,
        fast_offered,
        agent_tiers,
    } = edit;
    let mut cfg = config::Config::parse(&configuration)?;
    let (provider, model) = id.split_once('/').context("expected provider/model")?;
    let p = cfg
        .providers
        .iter_mut()
        .find(|p| p.id == provider)
        .context("unknown provider")?;
    for (values, value) in [(&mut p.contexts, context), (&mut p.outputs, output)] {
        if let Some(n) = value {
            values.insert(model.to_owned(), n);
        } else {
            values.remove(model);
        }
    }
    if let Some(choice) = api {
        let selected = (choice != "auto")
            .then(|| config::ModelApi::parse(&choice))
            .transpose()?;
        p.set_model_api(model, selected)?;
    }
    if let Some(offered) = fast_offered {
        p.set_fast_offered(model, offered)?;
    }
    if let Some(wire) = wire {
        if wire.is_empty() {
            p.upstream_names.remove(model);
        } else {
            p.upstream_names.insert(model.to_owned(), wire);
        }
    }
    let target = listed_id
        .as_deref()
        .map(|listed| {
            if listed.is_empty() {
                p.original_id(model)
            } else {
                listed
            }
        })
        .unwrap_or(model);
    if let Some(alias) = alias {
        let source = target.rsplit('/').next().unwrap_or(target).to_owned();
        cfg.set_usage_alias(&source, (!alias.is_empty()).then_some(alias.as_str()))?;
    }
    if let Some(tier) = tier {
        cfg.set_model_tier(&id, None, config::ModelTier::parse(&tier)?)?;
    }
    for (agent, tier) in agent_tiers.into_iter().flatten() {
        cfg.set_model_tier(&id, Some(&agent), config::ModelTier::parse(&tier)?)?;
    }
    if let Some(listed) = listed_id {
        cfg = cfg.renamed_model_id(&id, (!listed.is_empty()).then_some(&listed))?;
    }
    cfg.validate()?;
    cfg.to_json()
}

pub fn route_groups(configuration: String) -> Result<String> {
    let cfg = config::Config::parse(&configuration)?;
    let groups = cfg.resolved_groups();
    let harness_groups = crabforge_core::offline_agent::primary_group_ids(&cfg, &groups);
    let strategies: Vec<_> = config::data_dir()
        .and_then(|root| crabforge_core::routing_plugins::list(&root))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, enabled)| enabled.then_some(name))
        .collect();
    encode(
        &json!({"members":groups.members,"expanded":groups.expanded,"public_refs":groups.public_refs,"order":groups.ordered_names(&cfg.group_display_order),"harness_groups":harness_groups,"routing_plugins":strategies}),
    )
}

pub fn routing_templates(configuration: String) -> Result<String> {
    encode(&config::Config::parse(&configuration)?.routing_templates())
}

pub fn group_from_template(configuration: String, kind: String, name: String) -> Result<String> {
    let mut cfg = config::Config::parse(&configuration)?;
    cfg.add_template(&kind, &name)?;
    cfg.to_json()
}

pub fn match_group_models(configuration: String, patterns: Vec<String>) -> Result<Vec<String>> {
    let mut cfg = crabforge_core::config::Config::parse(&configuration)?;
    cfg.set_member_patterns("", patterns)?;
    Ok(cfg.expand_patterns("", &[]))
}

pub fn renamed_group(configuration: String, from: String, to: String) -> Result<String> {
    let cfg = config::Config::parse(&configuration)?.renamed_group(&from, &to)?;
    cfg.to_json()
}

pub fn copied_group(configuration: String, from: String) -> Result<String> {
    let (cfg, _) = config::Config::parse(&configuration)?.copied_group(&from, "")?;
    cfg.to_json()
}

pub fn shared_group(configuration: String, id: String) -> Result<String> {
    config::Config::parse(&configuration)?.share_group(&id)
}

pub fn imported_group(configuration: String, text: String, replace: bool) -> Result<String> {
    let (cfg, report) = config::Config::parse(&configuration)?.import_group(&text, replace)?;
    encode(&json!({"configuration": cfg, "report": report}))
}

pub fn ui_language() -> Result<String> {
    read_preference("ui-language")
}

fn read_preference(name: &str) -> Result<String> {
    match std::fs::read_to_string(config::data_dir()?.join(name)) {
        Ok(value) => Ok(value),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn set_ui_language(language: String) -> Result<()> {
    ensure!(
        matches!(
            language.as_str(),
            "" | "zh" | "en" | "fr" | "de" | "hi" | "ja" | "ko" | "pt" | "es"
        ),
        "unsupported UI language"
    );
    write_preference("ui-language", &language)
}

pub fn ui_layout() -> Result<String> {
    read_preference("ui-layout")
}

pub fn set_ui_layout(grid: bool) -> Result<()> {
    write_preference("ui-layout", if grid { "grid" } else { "list" })
}

pub fn ui_font() -> Result<String> {
    read_preference("ui-font")
}

pub fn set_ui_font(font: String) -> Result<()> {
    ensure!(
        matches!(font.as_str(), "google-sans" | "harmonyos-sans-sc"),
        "unsupported UI font"
    );
    write_preference("ui-font", &font)
}

fn write_preference(name: &str, value: &str) -> Result<()> {
    use std::io::Write;
    let dir = config::data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    file.write_all(value.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    Ok(())
}
pub fn presets() -> String {
    crabforge_core::catalog::presets().expect("valid embedded provider presets")
}

pub fn agents() -> String {
    json!(crabforge_core::agents::CLIENTS).to_string()
}

pub fn agent_rules() -> Result<String> {
    crabforge_core::rules::library(&config::data_dir()?, crabforge_core::rules::Edit::Read)
}

pub fn project_mcp_servers(project: String, agent: String) -> Result<String> {
    use crabforge_core::project_mcp::{self, Edit};
    project_mcp::edit(&config::data_dir()?, project.as_ref(), &agent, Edit::Read)
}

pub fn save_project_mcp_server(
    project: String,
    agent: String,
    name: String,
    source: String,
    revision: String,
    replace: bool,
) -> Result<String> {
    use crabforge_core::project_mcp::{self, Edit};
    project_mcp::edit(
        &config::data_dir()?,
        project.as_ref(),
        &agent,
        Edit::Save {
            name,
            source,
            expected: Some(revision),
            replace,
        },
    )
}

pub fn remove_project_mcp_server(
    project: String,
    agent: String,
    name: String,
    revision: String,
) -> Result<String> {
    use crabforge_core::project_mcp::{self, Edit};
    project_mcp::edit(
        &config::data_dir()?,
        project.as_ref(),
        &agent,
        Edit::Remove {
            name,
            expected: revision,
        },
    )
}

pub fn agent_skills() -> Result<String> {
    crabforge_core::skills::library(&config::data_dir()?, crabforge_core::skills::Edit::Read)
}

pub fn save_skill_group(
    name: String,
    old: Option<String>,
    skills: Vec<String>,
    revision: String,
) -> Result<String> {
    use crabforge_core::skills::{Edit, GroupEdit, library};
    library(
        &config::data_dir()?,
        Edit::Group {
            edit: GroupEdit::Set { name, old, skills },
            expected: Some(revision),
        },
    )
}

pub fn remove_skill_group(name: String, revision: String) -> Result<String> {
    use crabforge_core::skills::{Edit, GroupEdit, library};
    library(
        &config::data_dir()?,
        Edit::Group {
            edit: GroupEdit::Remove {
                name,
                skills: Vec::new(),
            },
            expected: Some(revision),
        },
    )
}

pub fn discover_agent_skills() -> Result<String> {
    crabforge_core::skills::discover(&config::data_dir()?)
}

pub fn check_agent_skill_update(name: String, revision: String) -> Result<String> {
    crabforge_core::skills::check_update(&config::data_dir()?, &name, &revision)
}

pub fn repository_skill_catalog(source: String) -> Result<String> {
    crabforge_core::skills::source_catalog(&config::data_dir()?, &source)
}

pub fn dismiss_skill_candidate(source: String) -> Result<()> {
    crabforge_core::skills::dismiss_candidate(&config::data_dir()?, &source)
}

pub fn agent_environment() -> Result<String> {
    use crabforge_core::environment::{self, Edit};
    environment::edit(&config::data_dir()?, Edit::Read, true)
}

pub fn save_agent_variable(
    name: String,
    value: String,
    agents: Vec<String>,
    old_name: Option<String>,
    revision: Option<String>,
) -> Result<String> {
    use crabforge_core::environment::{self, Edit};
    let previous = match (old_name, revision) {
        (Some(name), Some(revision)) => Some((name, revision)),
        (None, None) => None,
        _ => anyhow::bail!("an edited variable needs its original name and revision"),
    };
    environment::edit(
        &config::data_dir()?,
        Edit::Save {
            name,
            value,
            agents,
            previous,
        },
        true,
    )
}

pub fn remove_agent_variable(name: String, revision: String) -> Result<String> {
    use crabforge_core::environment::{self, Edit};
    environment::edit(&config::data_dir()?, Edit::Remove { name, revision }, true)
}

pub fn sync_agent_environment() -> Result<String> {
    use crabforge_core::environment::{self, Edit};
    environment::edit(&config::data_dir()?, Edit::Sync, true)
}

pub fn agent_hooks() -> Result<String> {
    use crabforge_core::hooks::{self, Edit};
    hooks::edit(&config::data_dir()?, Edit::Read)
}

pub fn save_agent_hook(
    source: String,
    old: Option<String>,
    revision: Option<String>,
) -> Result<String> {
    use crabforge_core::hooks::{self, Edit};
    anyhow::ensure!(
        old.is_some() == revision.is_some(),
        "an edited hook needs its original name and revision"
    );
    hooks::edit(
        &config::data_dir()?,
        Edit::Save {
            source,
            previous: old.zip(revision),
        },
    )
}

pub fn adopt_agent_hook(key: String, name: String) -> Result<String> {
    use crabforge_core::hooks::{self, Edit};
    hooks::edit(&config::data_dir()?, Edit::Adopt { key, name })
}

pub fn remove_agent_hook(name: String, revision: String) -> Result<String> {
    use crabforge_core::hooks::{self, Edit};
    hooks::edit(&config::data_dir()?, Edit::Remove { name, revision })
}

pub fn recover_agent_hook(key: String, restore: bool) -> Result<String> {
    use crabforge_core::hooks::{self, Edit};
    let edit = if restore {
        Edit::Restore { id: key }
    } else {
        Edit::RemoveInstalled { key }
    };
    hooks::edit(&config::data_dir()?, edit)
}

pub fn sync_agent_hooks() -> Result<String> {
    use crabforge_core::hooks::{self, Edit};
    hooks::edit(&config::data_dir()?, Edit::Sync)
}

pub fn project_agent_hooks(
    project: String,
    action: String,
    key: Option<String>,
    revision: Option<String>,
    agents: Vec<String>,
) -> Result<String> {
    use crabforge_core::hooks::{self, Edit, ProjectAssignment};
    let edit = match action.as_str() {
        "list" => Edit::Read,
        "sync" => Edit::Sync,
        "assign" => Edit::Assign(ProjectAssignment {
            name: key.context("missing hook name")?,
            revision: revision.context("missing assignment revision")?,
            agents,
        }),
        "remove-installed" => Edit::RemoveInstalled {
            key: key.context("missing hook key")?,
        },
        "restore" => Edit::Restore {
            id: key.context("missing hook backup ID")?,
        },
        _ => anyhow::bail!("unsupported project hook action"),
    };
    hooks::edit_project(&config::data_dir()?, std::path::Path::new(&project), edit)
}

pub fn claude_plugins(
    project: Option<String>,
    id: Option<String>,
    revision: Option<String>,
    enabled: Option<bool>,
) -> Result<String> {
    use crabforge_core::claude_plugins::{self, Edit};
    let edit = match (id.as_deref(), revision.as_deref(), enabled) {
        (None, None, None) => Edit::Read,
        (Some(id), Some(revision), Some(enabled)) => Edit::Set {
            id,
            revision,
            enabled,
        },
        _ => anyhow::bail!("a plugin edit needs an ID, revision and enabled state"),
    };
    claude_plugins::edit(
        &config::data_dir()?,
        project.as_deref().map(std::path::Path::new),
        edit,
    )
}

pub fn manage_claude_plugin(action: String, target: String) -> Result<String> {
    use crabforge_core::claude_plugins::{self, Manage};
    let action = match action.as_str() {
        "add-marketplace" => Manage::AddMarketplace,
        "update-marketplace" => Manage::UpdateMarketplace,
        "remove-marketplace" => Manage::RemoveMarketplace,
        "install" => Manage::Install,
        "update" => Manage::Update,
        "uninstall" => Manage::Uninstall,
        _ => anyhow::bail!("unsupported Claude Code plugin action"),
    };
    claude_plugins::manage(&config::data_dir()?, action, &target)
}

pub fn export_claude_plugin_settings() -> Result<String> {
    crabforge_core::claude_plugins::export_settings(&config::data_dir()?)
}

pub fn available_claude_plugins() -> Result<String> {
    crabforge_core::claude_plugins::available(&config::data_dir()?)
}

pub fn import_claude_plugin_settings(source: String) -> Result<String> {
    use crabforge_core::claude_plugins::{self, Edit};
    let dir = config::data_dir()?;
    claude_plugins::import_settings(&dir, &source)?;
    claude_plugins::edit(&dir, None, Edit::Read)
}

pub fn plugin_bundles() -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit};
    plugin_bundles::edit(&config::data_dir()?, Edit::Read)
}

pub fn pi_project_plugin_bundles(project: String) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit, PiProjectEdit};
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::PiProject {
            project: std::path::Path::new(&project),
            edit: PiProjectEdit::Read,
        },
    )
}

pub fn set_pi_project_plugin_bundle(
    project: String,
    name: String,
    project_revision: String,
    bundle_revision: Option<String>,
) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit, PiProjectEdit};
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::PiProject {
            project: std::path::Path::new(&project),
            edit: PiProjectEdit::Set {
                name: &name,
                project_revision: &project_revision,
                bundle_revision: bundle_revision.as_deref(),
            },
        },
    )
}

pub fn transfer_pi_project_plugin_bundles(
    project: String,
    project_revision: String,
    assignments: Option<String>,
) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit, PiProjectEdit};
    let project_revision = &project_revision;
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::PiProject {
            project: std::path::Path::new(&project),
            edit: match assignments.as_deref() {
                Some(assignments) => PiProjectEdit::Apply {
                    project_revision,
                    assignments,
                },
                None => PiProjectEdit::Export { project_revision },
            },
        },
    )
}

pub fn archive_pi_project_plugin_bundle(
    project: String,
    name: String,
    project_revision: String,
    output: String,
) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit, PiProjectEdit};
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::PiProject {
            project: std::path::Path::new(&project),
            edit: PiProjectEdit::Archive {
                name: &name,
                project_revision: &project_revision,
                output: std::path::Path::new(&output),
            },
        },
    )
}

pub enum ProjectPluginAgent {
    Pi,
    Claude,
    Codex,
    Antigravity,
}

fn edit_project_plugin_bundles(
    agent: ProjectPluginAgent,
    project: &str,
    edit: crabforge_core::plugin_bundles::ProjectEdit<'_>,
) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit, WorkspaceAgent};
    let project = std::path::Path::new(project);
    let operation = match agent {
        ProjectPluginAgent::Pi => Edit::PiProject { project, edit },
        ProjectPluginAgent::Claude => Edit::ClaudeProject { project, edit },
        ProjectPluginAgent::Codex => Edit::WorkspaceProject {
            agent: WorkspaceAgent::Codex,
            project,
            edit,
        },
        ProjectPluginAgent::Antigravity => Edit::WorkspaceProject {
            agent: WorkspaceAgent::Antigravity,
            project,
            edit,
        },
    };
    plugin_bundles::edit(&config::data_dir()?, operation)
}

pub fn project_plugin_bundles(agent: ProjectPluginAgent, project: String) -> Result<String> {
    use crabforge_core::plugin_bundles::ProjectEdit;
    edit_project_plugin_bundles(agent, &project, ProjectEdit::Read)
}

pub fn set_project_plugin_bundle(
    agent: ProjectPluginAgent,
    project: String,
    name: String,
    project_revision: String,
    bundle_revision: Option<String>,
) -> Result<String> {
    use crabforge_core::plugin_bundles::ProjectEdit;
    edit_project_plugin_bundles(
        agent,
        &project,
        ProjectEdit::Set {
            name: &name,
            project_revision: &project_revision,
            bundle_revision: bundle_revision.as_deref(),
        },
    )
}

pub fn transfer_project_plugin_bundles(
    agent: ProjectPluginAgent,
    project: String,
    project_revision: String,
    assignments: Option<String>,
) -> Result<String> {
    use crabforge_core::plugin_bundles::ProjectEdit;
    let project_revision = &project_revision;
    edit_project_plugin_bundles(
        agent,
        &project,
        match assignments.as_deref() {
            Some(assignments) => ProjectEdit::Apply {
                project_revision,
                assignments,
            },
            None => ProjectEdit::Export { project_revision },
        },
    )
}

pub fn archive_project_plugin_bundle(
    agent: ProjectPluginAgent,
    project: String,
    name: String,
    project_revision: String,
    output: String,
) -> Result<String> {
    use crabforge_core::plugin_bundles::ProjectEdit;
    edit_project_plugin_bundles(
        agent,
        &project,
        ProjectEdit::Archive {
            name: &name,
            project_revision: &project_revision,
            output: std::path::Path::new(&output),
        },
    )
}

pub fn preview_plugin_bundle(source: String) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit};
    plugin_bundles::edit(&config::data_dir()?, Edit::Preview { source: &source })
}

pub fn browse_plugin_bundle_marketplace(source: String) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit};
    plugin_bundles::edit(&config::data_dir()?, Edit::Marketplace { source: &source })
}

pub fn save_plugin_bundle(
    source: String,
    content: String,
    revision: Option<String>,
) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit};
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::Save {
            source: &source,
            content: &content,
            revision: revision.as_deref(),
        },
    )
}

pub fn remove_plugin_bundle(name: String, revision: String) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit};
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::Remove {
            name: &name,
            revision: &revision,
        },
    )
}

pub fn export_plugin_bundle(name: String, revision: String, output: String) -> Result<()> {
    use crabforge_core::plugin_bundles::{self, Edit};
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::Export {
            name: &name,
            revision: &revision,
            output: std::path::Path::new(&output),
        },
    )?;
    Ok(())
}

pub fn plugin_bundle_resources(
    name: String,
    revision: String,
    kind: String,
    path: String,
    copy: Option<String>,
) -> Result<String> {
    use crabforge_core::plugin_bundles::{self, Edit};
    plugin_bundles::edit(
        &config::data_dir()?,
        Edit::Resources {
            name: &name,
            revision: &revision,
            kind: &kind,
            path: &path,
            copy: copy.as_deref(),
        },
    )
}

pub fn agent_files(
    subagents: bool,
    project: Option<String>,
    action: String,
    source: Option<String>,
    name: Option<String>,
    revision: Option<String>,
) -> Result<String> {
    use crabforge_core::agent_files::{self, Edit, Entry, ImportRequest, Kind, ProjectAssignment};
    let kind = if subagents {
        Kind::Subagent
    } else {
        Kind::Command
    };
    let edit = match action.as_str() {
        "list" => Edit::Read,
        "discover" => Edit::Discover,
        "probe-source" => Edit::ProbeSource {
            source: source.context("missing source path or URL")?,
        },
        "import-source" => Edit::ImportSource {
            request: ImportRequest::from_json(
                source.as_deref().context("missing import request")?,
            )?,
        },
        "assign" => Edit::Assign(ProjectAssignment {
            name: name.context("missing subagent name")?,
            revision: revision.context("missing assignment revision")?,
            agents: nextjson::from_str(source.as_deref().context("missing assigned clients")?)
                .map_err(anyhow::Error::msg)?,
        }),
        "adopt" => Edit::Adopt {
            agent: name.context("missing client ID")?,
            path: source.context("missing native resource path")?,
            revision: revision.context("missing native resource revision")?,
        },
        "save" => {
            anyhow::ensure!(
                name.is_some() == revision.is_some(),
                "an edit needs its original name and revision"
            );
            Edit::Save {
                entry: Entry::from_json(source.as_deref().context("missing resource definition")?)?,
                previous: name.zip(revision),
            }
        }
        "remove" => Edit::Remove {
            name: name.context("missing resource name")?,
            revision: revision.context("missing resource revision")?,
        },
        "sync" => Edit::Sync,
        _ => anyhow::bail!("unknown resource action"),
    };
    agent_files::library(
        &config::data_dir()?,
        kind,
        project.as_deref().map(std::path::Path::new),
        edit,
    )
}

pub fn adopt_agent_skill(
    agent: String,
    name: String,
    path: String,
    content: String,
) -> Result<String> {
    crabforge_core::skills::library(
        &config::data_dir()?,
        crabforge_core::skills::Edit::Adopt {
            agent,
            name,
            path: path.into(),
            content,
        },
    )
}

pub fn project_mcp_library() -> Result<String> {
    use crabforge_core::project_mcp::library::{self, Edit};
    library::edit(&config::data_dir()?, Edit::Read)
}

pub async fn sign_in_mcp_server(
    name: String,
    revision: String,
    client_id: Option<String>,
    label: Option<String>,
) -> Result<()> {
    let dir = config::data_dir()?;
    let cancel = Arc::new(Notify::new());
    {
        let mut login = MCP_LOGIN.lock().await;
        ensure!(login.is_none(), "an MCP sign-in is already in progress");
        *login = Some((revision.clone(), cancel.clone()));
    }
    let result = Box::pin(crabforge_core::project_mcp::library::oauth::sign_in(
        &dir,
        &name,
        &revision,
        client_id.as_deref(),
        label.as_deref(),
        &cancel,
    ))
    .await;
    *MCP_LOGIN.lock().await = None;
    result.map(|_| ())
}

pub async fn cancel_mcp_sign_in(revision: String) {
    if let Some((expected, cancel)) = MCP_LOGIN.lock().await.as_ref()
        && *expected == revision
    {
        cancel.notify_one();
    }
}

pub fn mcp_server_accounts(name: String) -> Result<String> {
    crabforge_core::project_mcp::library::oauth::accounts(&config::data_dir()?, &name)
}

pub fn select_mcp_server_account(name: String, revision: String, id: String) -> Result<()> {
    crabforge_core::project_mcp::library::oauth::select_account(
        &config::data_dir()?,
        &name,
        &revision,
        &id,
    )
}

pub fn sign_out_mcp_server(name: String, revision: String, id: String) -> Result<()> {
    crabforge_core::project_mcp::library::oauth::remove_account(
        &config::data_dir()?,
        &name,
        &revision,
        &id,
    )
}

pub fn save_mcp_library_server(
    name: String,
    source: String,
    revision: Option<String>,
) -> Result<String> {
    use crabforge_core::project_mcp::library::{self, Edit};
    library::edit(
        &config::data_dir()?,
        Edit::Save {
            name,
            source,
            expected: revision,
        },
    )
}

pub fn assign_mcp_library_server(
    name: String,
    project: String,
    agent: String,
    enabled: bool,
    revision: String,
) -> Result<String> {
    use crabforge_core::project_mcp::library::{self, Edit};
    library::edit(
        &config::data_dir()?,
        Edit::Assign {
            name,
            project: project.into(),
            agent,
            enabled,
            expected: revision,
        },
    )
}

pub fn remove_mcp_library_server(name: String, revision: String) -> Result<String> {
    use crabforge_core::project_mcp::library::{self, Edit};
    library::edit(
        &config::data_dir()?,
        Edit::Remove {
            name,
            expected: revision,
        },
    )
}

pub fn sync_mcp_library() -> Result<String> {
    use crabforge_core::project_mcp::library::{self, Edit};
    library::edit(&config::data_dir()?, Edit::Sync)
}

pub fn import_agent_skill(
    source: String,
    agents: Vec<String>,
    revision: Option<String>,
) -> Result<String> {
    crabforge_core::skills::library(
        &config::data_dir()?,
        crabforge_core::skills::Edit::Import {
            source: source.into(),
            agents,
            expected: revision,
        },
    )
}

pub fn assign_agent_skill(name: String, agents: Vec<String>, revision: String) -> Result<String> {
    crabforge_core::skills::library(
        &config::data_dir()?,
        crabforge_core::skills::Edit::Assign {
            name,
            agents,
            expected: Some(revision),
        },
    )
}

pub fn remove_agent_skill(name: String, revision: String) -> Result<String> {
    crabforge_core::skills::library(
        &config::data_dir()?,
        crabforge_core::skills::Edit::Remove {
            name,
            expected: Some(revision),
        },
    )
}

pub fn sync_agent_skills() -> Result<String> {
    crabforge_core::skills::library(&config::data_dir()?, crabforge_core::skills::Edit::Sync)
}

pub fn save_agent_rule(
    old: Option<String>,
    revision: Option<String>,
    rule: String,
) -> Result<String> {
    crabforge_core::rules::library(
        &config::data_dir()?,
        crabforge_core::rules::Edit::Save {
            old,
            expected: revision,
            rule: decode(&rule)?,
        },
    )
}

pub fn remove_agent_rule(name: String, revision: String) -> Result<String> {
    crabforge_core::rules::library(
        &config::data_dir()?,
        crabforge_core::rules::Edit::Remove {
            name,
            expected: Some(revision),
        },
    )
}

pub fn sync_agent_rules() -> Result<String> {
    crabforge_core::rules::library(&config::data_dir()?, crabforge_core::rules::Edit::Sync)
}

pub fn agent_sessions(agent: Option<String>) -> Result<String> {
    use crabforge_core::agents::NativeAgent;

    let agent = agent
        .map(|id| NativeAgent::by_id(&id).context("unsupported session agent"))
        .transpose()?;
    encode(&crabforge_core::sessions::list(
        &config::data_dir()?,
        agent,
        50,
    )?)
}

pub fn preview_session_memory(agent: String, profile: String, session: String) -> Result<String> {
    let agent =
        crabforge_core::agents::NativeAgent::by_id(&agent).context("unsupported session agent")?;
    encode(&crabforge_core::memory::distill::preview(
        &config::data_dir()?,
        agent,
        Some(profile.as_ref()),
        &session,
    )?)
}

pub async fn propose_session_memory(
    agent: String,
    profile: String,
    session: String,
    model: String,
    revision: String,
) -> Result<String> {
    let agent =
        crabforge_core::agents::NativeAgent::by_id(&agent).context("unsupported session agent")?;
    encode(
        &crabforge_core::memory::distill::propose(
            &config::data_dir()?,
            agent,
            Some(profile.as_ref()),
            &session,
            &model,
            &revision,
        )
        .await?,
    )
}

pub fn memory_distillation_status() -> Result<String> {
    encode(&crabforge_core::memory::distill::schedule::status(
        &config::data_dir()?,
    )?)
}

pub fn configure_memory_distillation(model: Option<String>, days: i16) -> Result<String> {
    encode(&crabforge_core::memory::distill::schedule::configure(
        &config::data_dir()?,
        model.as_deref(),
        days,
    )?)
}

pub async fn run_memory_distillation() -> Result<String> {
    encode(&crabforge_core::memory::distill::schedule::run(&config::data_dir()?).await?)
}

pub fn memory_tidy_status() -> Result<String> {
    encode(&crabforge_core::memory::tidy::status(&config::data_dir()?)?)
}

pub fn configure_memory_tidy(model: Option<String>) -> Result<String> {
    encode(&crabforge_core::memory::tidy::configure(
        &config::data_dir()?,
        model.as_deref(),
    )?)
}

pub async fn run_memory_tidy(model: String) -> Result<String> {
    let dir = config::data_dir()?;
    crabforge_core::memory::tidy::run(&dir, Some(&model)).await?;
    tokio::task::spawn_blocking(move || encode(&crabforge_core::memory::tidy::status(&dir)?))
        .await?
}

pub fn undo_memory_tidy() -> Result<String> {
    let dir = config::data_dir()?;
    crabforge_core::memory::tidy::undo(&dir)?;
    encode(&crabforge_core::memory::tidy::status(&dir)?)
}

pub fn search_memories(query: String) -> Result<String> {
    encode(&crabforge_core::memory::search(
        &config::data_dir()?,
        decode(&query)?,
    )?)
}

pub async fn backup_schedule(
    section: String,
    action: String,
    revision: Option<String>,
) -> Result<String> {
    let section = crabforge_core::backup_sync::Section::parse(&section)?;
    let dir = config::data_dir()?;
    tokio::task::spawn_blocking(move || {
        encode(&section.manage(&dir, &action, revision.as_deref())?)
    })
    .await?
}

pub async fn synchronize_memories(
    url: String,
    user: String,
    password: String,
    passphrase: String,
    revision: Option<String>,
    every: Option<u8>,
) -> Result<String> {
    synchronize_backup(
        "memory".into(),
        url,
        user,
        password,
        passphrase,
        revision,
        every,
    )
    .await
}

pub async fn synchronize_backup(
    section: String,
    url: String,
    user: String,
    password: String,
    passphrase: String,
    revision: Option<String>,
    every: Option<u8>,
) -> Result<String> {
    let password = zeroize::Zeroizing::new(password);
    let passphrase = zeroize::Zeroizing::new(passphrase);
    let section = crabforge_core::backup_sync::Section::parse(&section)?;
    let dir = config::data_dir()?;
    encode(
        &tokio::task::spawn_blocking(move || {
            section.synchronize(
                &dir,
                crabforge_core::backup_sync::Options {
                    url: &url,
                    user: &user,
                    password: &password,
                    passphrase: &passphrase,
                    revision: revision.as_deref(),
                },
                every,
            )
        })
        .await??,
    )
}

pub fn memory_project_key(project: String) -> Result<String> {
    crabforge_core::memory::project_key(project.as_ref())
}

pub fn save_memory(
    id: Option<String>,
    revision: Option<String>,
    changes: String,
) -> Result<String> {
    encode(&crabforge_core::memory::save(
        &config::data_dir()?,
        id.as_deref(),
        revision.as_deref(),
        decode(&changes)?,
    )?)
}

pub fn project_instruction_agents() -> Vec<String> {
    crabforge_core::project_instructions::agents()
        .map(str::to_owned)
        .collect()
}

pub fn project_instructions(project: String, agent: String) -> Result<String> {
    encode(&crabforge_core::project_instructions::read(
        &config::data_dir()?,
        project.as_ref(),
        &agent,
    )?)
}

pub fn edit_project_instructions(
    project: String,
    agent: String,
    revision: String,
    text: Option<String>,
) -> Result<()> {
    crabforge_core::project_instructions::edit(
        &config::data_dir()?,
        project.as_ref(),
        &agent,
        &revision,
        text.as_deref(),
    )
}

pub fn project_memory_digest(project: String) -> Result<String> {
    crabforge_core::memory::project_digest(&config::data_dir()?, project.as_ref())
}

pub fn publish_project_memory(
    project: String,
    agent: String,
    revision: String,
    preview: String,
) -> Result<()> {
    crabforge_core::project_instructions::publish_memory(
        &config::data_dir()?,
        project.as_ref(),
        &agent,
        &revision,
        Some(&preview),
    )
}

pub fn instruction_sets() -> Result<String> {
    crabforge_core::project_instructions::sets::library(&config::data_dir()?, None)
}

pub fn save_instruction_set(
    id: String,
    name: String,
    text: String,
    enabled: bool,
    agents: Vec<String>,
    revision: String,
    file: Option<String>,
) -> Result<String> {
    use crabforge_core::project_instructions::sets::{self, Edit, Set};
    let change = Edit::Save(Set {
        id,
        name,
        text,
        file,
        on: enabled,
        agents,
    });
    sets::library(&config::data_dir()?, Some((change, &revision)))
}

pub fn move_instruction_set(id: String, up: bool, revision: String) -> Result<String> {
    use crabforge_core::project_instructions::sets::{self, Edit};
    sets::library(
        &config::data_dir()?,
        Some((Edit::Move { id, up }, &revision)),
    )
}

pub fn remove_instruction_set(id: String, revision: String) -> Result<String> {
    use crabforge_core::project_instructions::sets::{self, Edit};
    sets::library(&config::data_dir()?, Some((Edit::Remove(id), &revision)))
}

pub fn save_instruction_extra(agent: String, text: String, revision: String) -> Result<String> {
    use crabforge_core::project_instructions::sets::{self, Edit};
    sets::library(
        &config::data_dir()?,
        Some((Edit::Extra { agent, text }, &revision)),
    )
}

pub fn stop_following_instructions(agent: String, revision: String) -> Result<String> {
    use crabforge_core::project_instructions::sets::{self, Edit};
    sets::library(
        &config::data_dir()?,
        Some((Edit::StopFollowing(agent), &revision)),
    )
}

pub fn compose_instructions(
    agent: String,
    revision: Option<String>,
    follow: Option<bool>,
) -> Result<String> {
    encode(&crabforge_core::project_instructions::sets::preview(
        &config::data_dir()?,
        &agent,
        revision.as_deref(),
        follow.unwrap_or_default(),
    )?)
}

pub fn agent_instructions(agent: String) -> Result<String> {
    encode(&crabforge_core::project_instructions::read_agent(
        &config::data_dir()?,
        &agent,
    )?)
}

pub fn edit_agent_instructions(
    agent: String,
    revision: String,
    text: Option<String>,
) -> Result<()> {
    crabforge_core::project_instructions::edit_agent(
        &config::data_dir()?,
        &agent,
        &revision,
        text.as_deref(),
    )
}

pub fn agent_memory_digest(agent: String) -> Result<String> {
    let owner = crabforge_core::project_instructions::instruction_owner(&agent);
    crabforge_core::memory::agent_digest(&config::data_dir()?, Some(owner))
}

pub fn publish_agent_memory(agent: String, revision: String, preview: String) -> Result<()> {
    crabforge_core::project_instructions::publish_agent_memory(
        &config::data_dir()?,
        &agent,
        &revision,
        Some(&preview),
    )
}

pub fn configure_agent_memory_publication(
    agent: String,
    enabled: bool,
    revision: String,
) -> Result<()> {
    crabforge_core::project_instructions::publication::configure(
        &config::data_dir()?,
        &agent,
        enabled,
        &revision,
    )
}

pub fn omp_profiles() -> Result<String> {
    use crabforge_core::agents::omp_profiles;
    let profiles = omp_profiles::list(&config::data_dir()?, &omp_profiles::installed()?)?;
    let profiles = profiles
        .iter()
        .map(|p| {
            let directory = p
                .directory
                .to_str()
                .context("profile path must be valid UTF-8")?;
            Ok(json!({"name":p.name,"active":p.active,"directory":directory}))
        })
        .collect::<Result<Vec<_>>>()?;
    encode(&profiles)
}

pub fn omp_advisor(profile: String) -> Result<String> {
    use crabforge_core::agents::{omp_profiles, omp_settings};
    let home = omp_profiles::settings_directory(&config::data_dir()?, Some(&profile))?;
    encode(&omp_settings::read_advisor(&home)?)
}

pub fn save_omp_advisor(profile: String, previous: String, changes: String) -> Result<()> {
    use crabforge_core::agents::{omp_profiles, omp_settings};
    let home = omp_profiles::settings_directory(&config::data_dir()?, Some(&profile))?;
    omp_settings::save_advisor(&home, Some(&decode(&previous)?), &decode(&changes)?)?;
    Ok(())
}

pub fn omp_thinking(profile: String) -> Result<String> {
    use crabforge_core::agents::{omp_profiles, omp_settings};
    let home = omp_profiles::settings_directory(&config::data_dir()?, Some(&profile))?;
    encode(&omp_settings::read_thinking(&home)?)
}

pub fn sync_omp_catalog(profile: String) -> Result<u32> {
    let count = crabforge_core::agents::omp_catalog::sync(&config::data_dir()?, Some(&profile))?;
    Ok(count.try_into()?)
}

pub fn omp_protocol(profile: String) -> Result<String> {
    crabforge_core::agents::omp_catalog::read_protocol(&config::data_dir()?, Some(&profile))
}

pub fn save_omp_protocol(profile: String, previous: String, protocol: String) -> Result<()> {
    crabforge_core::agents::omp_catalog::set_protocol(
        &config::data_dir()?,
        Some(&profile),
        &protocol,
        Some(&previous),
    )
}

pub fn omp_roles(profile: String) -> Result<String> {
    use crabforge_core::agents::{omp_profiles, omp_settings::roles};
    let dir = config::data_dir()?;
    let home = omp_profiles::settings_directory(&dir, Some(&profile))?;
    encode(&roles::read_roles(&home, &config::load(&dir)?)?)
}

pub fn save_omp_role(
    profile: String,
    previous: String,
    role: String,
    model: Option<String>,
) -> Result<()> {
    use crabforge_core::agents::{omp_profiles, omp_settings::roles};
    let dir = config::data_dir()?;
    let home = omp_profiles::settings_directory(&dir, Some(&profile))?;
    roles::save_role(
        &home,
        &config::load(&dir)?,
        &role,
        model.as_deref(),
        Some(&decode(&previous)?),
    )
}

pub fn save_omp_thinking(profile: String, previous: String, changes: String) -> Result<()> {
    use crabforge_core::agents::{omp_profiles, omp_settings};
    let home = omp_profiles::settings_directory(&config::data_dir()?, Some(&profile))?;
    omp_settings::save_thinking(&home, Some(&decode(&previous)?), &decode(&changes)?)?;
    Ok(())
}

pub async fn discover_models(endpoints: String, key_env: String) -> Result<Vec<String>> {
    crabforge_core::catalog::discover(&decode(&endpoints)?, &key_env).await
}

pub async fn discover_model_catalog(
    endpoints: String,
    key_env: String,
    remote_gateway: bool,
    inline_key: Option<String>,
    provider_id: Option<String>,
) -> Result<String> {
    let inline_key = inline_key.map(zeroize::Zeroizing::new);
    let endpoints = decode(&endpoints)?;
    let catalog = crabforge_core::catalog::discover_with_key(
        &config::data_dir()?,
        &endpoints,
        &key_env,
        remote_gateway,
        inline_key.as_ref().map(|key| key.as_str()),
    )
    .await?;
    let mut provider = if let Some(id) = provider_id {
        config::load(&config::data_dir()?)?
            .providers
            .into_iter()
            .find(|p| p.id == id)
            .context("unknown provider")?
    } else {
        decode(r#"{"id":"","models":[]}"#)?
    };
    let models = catalog.preview(
        &mut provider,
        endpoints,
        remote_gateway,
        &key_env,
        inline_key.is_some(),
    )?;
    encode(&json!({
        "models":models, "free_models":provider.free_models,
        "auth_header":provider.endpoints.auth_header,
        "model_directory":provider.model_directory, "catalog_specs":provider.catalog_specs,
        "model_protocols":provider.model_protocols, "model_variants":provider.model_variants,
        "model_reasoning_levels":provider.model_reasoning_levels,
    }))
}

pub async fn refresh_provider_catalog(id: String) -> Result<()> {
    Service::refresh_provider(&config::data_dir()?, &id, &WEB_BROWSERS).await?;
    reload_running_model_catalog().await
}

async fn reload_running_model_catalog() -> Result<()> {
    if let Some(service) = SERVER.lock().await.as_ref() {
        service.reload_model_catalog()?;
    }
    Ok(())
}

pub async fn register_subscription_plugin(id: String, manifest: String) -> Result<()> {
    crabforge_core::subscription_plugins::register(
        &config::data_dir()?,
        &id,
        std::path::Path::new(&manifest),
    )?;
    reload_running_model_catalog().await
}

pub async fn native_plugin_registry(index: String) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        encode(&crabforge_core::subscription_plugins::browse_registry(
            std::path::Path::new(&index),
        )?)
    })
    .await?
}

pub async fn native_plugin_runtime(id: String) -> Result<Option<String>> {
    tokio::task::spawn_blocking(move || {
        use crabforge_core::agents::installed_command;
        let command = match id.as_str() {
            "workbuddy" => installed_command("codebuddy", "", "node"),
            "qoder" => installed_command("qoder", "", "node"),
            "trae" => installed_command("traecli", "", "node"),
            "kiro" => installed_command("kiro-cli", "", "node"),
            "opencode-zen-free" => DesktopClient::OpenCode.command(),
            "copilot-subscription" => installed_command("copilot-runtime", "", ""),
            "antigravity-plugin" => DesktopClient::Antigravity.command(),
            _ => return None,
        }
        .ok()?;
        // The adapter takes one native path. An npm interpreter without its script is unusable.
        if command.get_args().next().is_some() {
            return None;
        }
        command.get_program().to_str().map(str::to_owned)
    })
    .await
    .map_err(Into::into)
}

pub async fn install_native_plugin(
    index: String,
    id: String,
    sha256: String,
    runtime: Option<String>,
    environment: Vec<String>,
) -> Result<()> {
    let root = config::data_dir()?;
    tokio::task::spawn_blocking(move || {
        crabforge_core::subscription_plugins::install_from_registry(
            &root,
            std::path::Path::new(&index),
            &id,
            &sha256,
            runtime.as_deref().map(std::path::Path::new),
            &environment,
        )
    })
    .await??;
    reload_running_model_catalog().await
}

pub async fn subscription_plugin_accounts(plugin: String) -> Result<String> {
    encode(&crabforge_core::subscription_plugins::accounts(&config::data_dir()?, &plugin).await?)
}

pub async fn update_subscription_account(
    plugin: String,
    account: String,
    changes: String,
) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        crabforge_core::subscription_plugins::update_account(
            &config::data_dir()?,
            &plugin,
            &account,
            decode(&changes)?,
        )
    })
    .await?
}

pub async fn authorize_subscription_plugin(
    plugin: String,
    account: String,
    sign_in: bool,
) -> Result<bool> {
    let root = config::data_dir()?;
    let operation =
        crabforge_core::subscription_plugins::authorize(&root, &plugin, &account, sign_in);
    if !sign_in {
        return operation.await.map(|()| true);
    }
    let cancel = Arc::new(Notify::new());
    {
        let mut pending = PLUGIN_LOGIN.lock().await;
        ensure!(
            pending.is_none(),
            "a subscription plugin sign-in is already open"
        );
        *pending = Some(cancel.clone());
    }
    let result = tokio::select! {
        result = operation => result.map(|()| true),
        _ = cancel.notified() => Ok(false),
    };
    *PLUGIN_LOGIN.lock().await = None;
    result
}

pub async fn cancel_subscription_plugin_login() {
    if let Some(pending) = PLUGIN_LOGIN.lock().await.as_ref() {
        pending.notify_one();
    }
}

pub fn subscription_usage_providers(configuration: String) -> Result<Vec<String>> {
    let config = config::Config::parse(&configuration)?;
    Ok(crabforge_core::usage::available(&config)
        .into_iter()
        .map(str::to_owned)
        .collect())
}

pub async fn provider_subscription_usage(id: String) -> Result<String> {
    encode(&crabforge_core::usage::provider(&config::data_dir()?, &id).await?)
}

pub async fn quota_history(shared: bool) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        encode(&crabforge_core::usage::history::quota_history(
            &config::data_dir()?,
            shared,
        )?)
    })
    .await?
}

pub async fn usage_history(days: u8, by: String, shared: bool) -> Result<String> {
    if let Some(service) = SERVER.lock().await.as_ref() {
        service.flush_usage().await;
    }
    tokio::task::spawn_blocking(move || {
        encode(&crabforge_core::usage::history::report_with_shared(
            &config::data_dir()?,
            days,
            &by,
            shared,
        )?)
    })
    .await?
}

pub fn gateway_key() -> Result<String> {
    config::token(&config::data_dir()?)
}

pub async fn transfer_account_groups(
    operation: String,
    location: String,
    passphrase: String,
    user: Option<String>,
    password: Option<String>,
    revision: Option<String>,
    every: Option<u8>,
) -> Result<String> {
    use crabforge_core::gateway::keys::account_groups;
    if operation == "sync" {
        return synchronize_backup(
            "groups".into(),
            location,
            user.unwrap_or_default(),
            password.unwrap_or_default(),
            passphrase,
            revision,
            every,
        )
        .await;
    }
    let passphrase = zeroize::Zeroizing::new(passphrase);
    let root = config::data_dir()?;
    tokio::task::spawn_blocking(move || {
        let result = match operation.as_str() {
            "export" => {
                account_groups::export(&root, std::path::Path::new(&location), &passphrase)?
            }
            "import" => account_groups::import_reviewed(
                &root,
                std::path::Path::new(&location),
                &passphrase,
                revision.as_deref(),
            )?,
            _ => anyhow::bail!("unknown account group transfer operation"),
        };
        encode(&result)
    })
    .await?
}

#[derive(Default)]
pub struct GatewayLimitScope {
    pub models: Vec<String>,
    pub index: Option<u8>,
    pub account: Option<String>,
    pub window: Option<String>,
    pub stop_at: Option<f64>,
}

pub async fn gateway_key_limit(
    id: String,
    period: String,
    tokens: Option<String>,
    cost: Option<f64>,
    count_cache: bool,
    scope: Option<GatewayLimitScope>,
) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        use crabforge_core::gateway::keys::budget;
        let scope = scope.unwrap_or_default();
        encode(&budget::edit(
            &config::data_dir()?,
            &id,
            &period,
            budget::Options {
                tokens: tokens.map(|s| s.parse()).transpose()?,
                cost,
                count_cache,
                models: scope.models,
                index: scope.index.map(usize::from),
                account: scope.account,
                window: scope.window,
                stop_at: scope.stop_at,
                add: scope.index.is_none()
                    && !matches!(period.as_str(), "list" | "reset" | "remove" | "off"),
            },
        )?)
    })
    .await?
}

pub struct GatewayIssue {
    pub name: String,
    pub issuer: Option<String>,
    pub ttl: String,
    pub read_only: bool,
    pub models: Vec<String>,
    pub accounts: Vec<String>,
    pub mcp: Vec<String>,
    pub tokens: Option<String>,
    pub cost: Option<f64>,
}

pub async fn issue_gateway_key(request: GatewayIssue) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        use crabforge_core::gateway::keys;
        encode(&keys::issue(
            &config::data_dir()?,
            request.issuer.as_deref(),
            keys::Issue {
                name: request.name,
                ttl: request.ttl,
                read_only: request.read_only,
                models: request.models,
                accounts: request.accounts,
                mcp: request.mcp,
                tokens: request.tokens.map(|s| s.parse()).transpose()?,
                cost: request.cost,
            },
        )?)
    })
    .await?
}

pub async fn manage_gateway_keys(
    action: String,
    id: String,
    name: String,
    models: Vec<String>,
    accounts: Vec<String>,
    mcp: Option<Vec<String>>,
    credential: Option<String>,
) -> Result<String> {
    if action == "directory" {
        return crabforge_core::gateway::local_directory(&config::data_dir()?, false, None, None)
            .await;
    }
    tokio::task::spawn_blocking(move || {
        use crabforge_core::gateway::keys;
        if action == "provider-accounts" {
            let root = config::data_dir()?;
            let config = config::load(&root)?;
            let provider = config
                .providers
                .iter()
                .find(|p| p.id == id)
                .ok_or_else(|| anyhow::anyhow!("unknown provider"))?;
            return encode(&crabforge_core::gateway::provider_accounts(
                &root, provider,
            )?);
        }
        encode(&keys::manage_scoped(
            &config::data_dir()?,
            &action,
            &id,
            &name,
            keys::Scope {
                models,
                accounts,
                mcp: mcp.unwrap_or_default(),
            },
            credential.as_deref(),
        )?)
    })
    .await?
}

pub fn client_models(configuration: String) -> Result<Vec<String>> {
    crabforge_core::client_setup::available_models(&config::Config::parse(&configuration)?)
}

pub fn generation_models(configuration: String) -> Result<(Vec<String>, Vec<String>)> {
    crabforge_core::gateway::generation_models(&config::Config::parse(&configuration)?)
}

pub fn search_providers(configuration: String) -> Result<Vec<String>> {
    Ok(crabforge_core::gateway::search_providers(
        &config::Config::parse(&configuration)?,
    ))
}

pub async fn client_profiles() -> Result<String> {
    tokio::task::spawn_blocking(|| {
        crabforge_core::client_setup::profiles::snapshot(&config::data_dir()?)
    })
    .await?
}

pub async fn save_client_profile(
    previous: String,
    name: String,
    selections: Option<String>,
) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        let profile = selections
            .as_deref()
            .map(nextjson::from_str)
            .transpose()
            .map_err(anyhow::Error::msg)?;
        crabforge_core::client_setup::profiles::save(
            &config::data_dir()?,
            &previous,
            &name,
            profile,
        )
    })
    .await?
}

pub async fn apply_client_profile(previous: String, name: String) -> Result<Vec<String>> {
    tokio::task::spawn_blocking(move || {
        Ok(
            crabforge_core::client_setup::profiles::apply(&config::data_dir()?, &previous, &name)?
                .into_iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
        )
    })
    .await?
}

pub async fn agy_shared_gateway() -> Result<bool> {
    tokio::task::spawn_blocking(crabforge_core::client_setup::agy::shared_gateway).await?
}

pub async fn agy_subagent(previous: String, selected: Option<String>) -> Result<String> {
    let editing = selected.is_some();
    let current = tokio::task::spawn_blocking(move || {
        crabforge_core::client_setup::agy::subagent(
            &config::data_dir()?,
            Some(&previous),
            selected.as_deref(),
        )
    })
    .await??;
    if editing {
        reload_running_model_catalog().await?;
    }
    Ok(current)
}

pub async fn agy_fast_tools(enabled: Option<bool>) -> Result<bool> {
    tokio::task::spawn_blocking(move || {
        let status = crabforge_core::fast_tools::configure(&config::data_dir()?, enabled)?;
        Ok(status["enabled"].as_bool().unwrap_or(false))
    })
    .await?
}

pub async fn agent_gateway_efforts(client: String, model: String) -> Result<Vec<String>> {
    use crabforge_core::client_setup::{Client, gateway_efforts};
    tokio::task::spawn_blocking(move || {
        gateway_efforts(&config::data_dir()?, Client::parse(&client)?, &model)
    })
    .await?
}

pub async fn configure_gateway_client(
    client: String,
    model: Option<String>,
    effort: Option<String>,
    file: Option<String>,
    web_run: Option<String>,
) -> Result<String> {
    use crabforge_core::client_setup::{Client, Options, install_with_options};

    let client = Client::parse(&client)?;
    tokio::task::spawn_blocking(move || {
        let path = install_with_options(
            &config::data_dir()?,
            client,
            Options {
                model: model.as_deref(),
                effort: effort.as_deref(),
                file: file.as_deref().map(std::path::Path::new),
                web_run: web_run.as_deref().map(str::parse).transpose()?,
            },
        )?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await?
}

pub fn visit_web(site: String) -> Result<()> {
    config::open_web(&site)
}
pub fn node_id() -> Result<String> {
    Ok(peer::identity(&config::data_dir()?)?
        .public()
        .to_peer_id()
        .to_string())
}

pub async fn save_configuration(previous: String, text: String) -> Result<()> {
    let guard = SERVER.lock().await;
    validate_live_save(guard.as_ref(), &previous, &text)?;
    let dir = config::data_dir()?;
    if let Some(service) = guard.as_ref().filter(|s| s.running()) {
        config::save(&dir, &previous, &text)?;
        service.reload_model_catalog()?;
    } else {
        tokio::task::spawn_blocking(move || config::save_and_sync_projects(&dir, &previous, &text))
            .await??;
    }
    Ok(())
}

fn validate_live_save(service: Option<&Service>, previous: &str, text: &str) -> Result<()> {
    if service.is_some_and(Service::running) {
        let mut allowed = config::Config::parse(previous)?;
        let updated = allowed.parse_edit(text)?;
        allowed.providers.clone_from(&updated.providers);
        allowed
            .disabled_providers
            .clone_from(&updated.disabled_providers);
        allowed.agy_subagent.clone_from(&updated.agy_subagent);
        for (group, pick) in &updated.group_picks {
            if allowed.group_picks.get(group) != Some(pick) {
                allowed.pick_member(group, pick)?;
            }
        }
        ensure!(
            allowed.to_json()? == updated.to_json()?,
            "stop the gateway before editing settings outside providers and live model selections"
        );
    }
    Ok(())
}

pub async fn save_configuration_with_provider_key(
    previous: String,
    text: String,
    provider: String,
    key: String,
) -> Result<()> {
    let key = zeroize::Zeroizing::new(key);
    let guard = SERVER.lock().await;
    validate_live_save(guard.as_ref(), &previous, &text)?;
    config::save_with_provider_key(&config::data_dir()?, &previous, &text, &provider, &key)?;
    if let Some(service) = guard.as_ref().filter(|s| s.running()) {
        service.reload_model_catalog()?;
    }
    Ok(())
}

pub async fn set_running(on: bool) -> Result<()> {
    let mut server = SERVER.lock().await;
    if on && server.as_ref().is_none_or(|s| !s.running()) {
        if let Some(previous) = server.take() {
            previous.stop().await;
        }
        *server =
            Some(Service::start_with_browsers(&config::data_dir()?, WEB_BROWSERS.clone()).await?);
    }
    if !on && let Some(previous) = server.take() {
        previous.stop().await;
    }
    Ok(())
}

pub async fn status() -> Result<String> {
    let guard = SERVER.lock().await;
    let server = guard.as_ref();
    let (pending, attempts) = server.map(Service::attempts).unwrap_or_default();
    let usage_failures = server.map_or(0, Service::usage_failures);
    let otel_failures = server.map_or(0, Service::otel_failures);
    let running = server.is_some_and(Service::running);
    let address = server.map(|s| s.addr);
    let peer = server
        .and_then(|s| s.peer.as_ref())
        .map(|p| p.address.to_string());
    drop(guard);
    let tunnel = TUNNEL.lock().await;
    let tunnel = tunnel
        .as_ref()
        .filter(|t| !t.task.is_finished())
        .map(|t| t.address);
    let status = json!({"running":running,"address":address,"peer":peer,"attempts":attempts,"pending":pending,"usage_failures":usage_failures,"otel_failures":otel_failures,"version":crabforge_core::VERSION,"tunnel":tunnel});
    encode(&status)
}
