//! Image and video tools share the gateway's regular model dispatch. Only
//! opaque job IDs and anonymous, temporary image files outlive the call.
use super::{
    Access, GENERATION_TIMEOUT, Gateway, IMAGE, Settings, builtin, denied, error, failure,
    model::{Availability, Policy, Purpose},
    request_key, result, tool_settings, vision,
};
use crate::{
    config::{Config, Provider},
    gateway::{
        Api, Destination, Inbound, Origin, Route, Target, admin, forward, session::Caller, video,
    },
    service::Connection,
};
use anyhow::{Context, Result, ensure};
use axum_core::response::{IntoResponse, Response};
use http::{HeaderMap, Method, StatusCode, header, request::Parts};
use http_body_util::{BodyExt, Limited};
use nextjson::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::OwnedSemaphorePermit,
    time::{sleep, timeout},
};

mod files;
mod input;
mod jobs;
pub(super) use jobs::Store;
use jobs::{Job, Output};

const DRAW: &str = "generate_image";
const FILM: &str = "generate_video";
const RESULT: &str = "generation_result";
const WAIT: Duration = Duration::from_secs(20);
const IMAGE_API: &str = "images/generations";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Image,
    Video,
}

impl Kind {
    fn parse(tool: &str) -> Option<Self> {
        match tool {
            DRAW => Some(Self::Image),
            FILM => Some(Self::Video),
            _ => None,
        }
    }

    fn tool(self) -> &'static str {
        match self {
            Self::Image => DRAW,
            Self::Video => FILM,
        }
    }

    pub(super) fn setting(self, cfg: &Settings) -> &str {
        match self {
            Self::Image => &cfg.image_gen,
            Self::Video => &cfg.video_gen,
        }
    }

    pub(super) fn accepts(self, gw: &Gateway, t: Target, configured: &str) -> bool {
        let p = &gw.config.providers[t.provider];
        self.supports(p, &p.models[t.model], configured)
    }

    fn supports(self, p: &Provider, name: &str, configured: &str) -> bool {
        if p.owner_only() || p.subscription_plugin.is_some() || p.delisted(name) {
            return false;
        }
        if self == Self::Video {
            return matches!(
                Api::Chat(video::CREATE).destination(p, name),
                Some(Destination::Upstream(..))
            );
        }
        Self::draws(p, name, configured)
            && matches!(
                Api::Chat(IMAGE_API).destination(p, name),
                Some(Destination::Upstream(..))
            )
    }

    fn draws(p: &Provider, name: &str, configured: &str) -> bool {
        if let Some(m) = p
            .catalog_specs
            .get(name)
            .and_then(|s| s.modalities.as_ref())
            .filter(|m| !m.output.is_empty())
        {
            return m.output.iter().any(|v| v == "image");
        }
        let original = p.original_id(name);
        let leaf = original.rsplit('/').next().unwrap_or(original);
        // OpenAI-compatible relays often omit output modalities. An explicit
        // default may identify such a model, but never widen a mixed group.
        configured.split_once('/') == Some((p.id.as_str(), name))
            || [
                "gpt-image-",
                "dall-e-",
                "grok-imagine-image",
                "qwen-image",
                "wan2.7-image",
                "doubao-seedream-",
            ]
            .iter()
            .any(|prefix| leaf.starts_with(prefix))
            || crate::media::minimax::destination(&p.endpoints, original).is_some()
            || crate::media::ark::image_model(&p.endpoints, original)
    }

    fn policy(self, cfg: &Settings, network: bool) -> Policy<'_> {
        Policy {
            configured: self.setting(cfg),
            network,
            native: false,
            purpose: Purpose::Generation(self),
            scope: None,
        }
    }

    fn choices<'a>(self, gw: &'a Gateway, access: &'a Access, cfg: &Settings) -> Vec<Choice<'a>> {
        let configured = self.setting(cfg);
        if cfg.image_gen == "off" || configured == "off" || !access.tool(IMAGE, self.tool()) {
            return Vec::new();
        }
        let policy = self.policy(cfg, false);
        let automatic = matches!(configured, "" | "auto");
        let selected = (!automatic).then(|| gw.resolve(configured)).flatten();
        let mut choices = Vec::new();
        let mut best = None;
        for (public, id) in access.catalog(gw) {
            let route = gw.routes[id];
            // Bare catalog spellings can point at automatic groups. Keep
            // them out of the menu so a bare ID must be unambiguous.
            let group = match route {
                Route::Model(t) if gw.config.providers[t.provider].models[t.model] != id => false,
                Route::Group { .. } if id.starts_with("group/") || id.starts_with("auto/") => true,
                _ => continue,
            };
            let state = policy.availability(gw, access, route, &cfg.group_picks);
            if matches!(state, Availability::Unavailable) {
                continue;
            }
            let default = selected.is_some_and(|(name, target)| name == id || matches!(
                (route, target), (Route::Group{index, ..}, Route::Group{index: chosen, ..}) if index == *chosen
            ));
            let rank = (
                default,
                matches!(state, Availability::Ready),
                matches!(route, Route::Model(_)),
            );
            if best.is_none_or(|(r, _)| rank > r) {
                best = Some((rank, choices.len()));
            }
            choices.push(Choice {
                public,
                id,
                group,
                default: default || automatic,
            });
        }
        if let Some((_, position)) = best {
            choices.swap(0, position);
        }
        choices
    }
}

/// Build the desktop menus offline, including nested groups whose currently
/// selected branch can actually serve this kind. Hidden leaves can still
/// make their group eligible without appearing as a direct choice.
pub fn generation_models(cfg: &Config) -> Result<(Vec<String>, Vec<String>)> {
    let groups = cfg.resolved_groups();
    let hidden = cfg.unlisted_model_ids(&groups);
    let order = Config::group_order(&groups.members)?;
    let menu =
        |kind: Kind, configured: &str| {
            let mut available = std::collections::BTreeSet::new();
            let mut direct = Vec::new();
            for p in &cfg.providers {
                if cfg.disabled_providers.contains(&p.id) || p.account_only() {
                    continue;
                }
                let mut endpoints = p.endpoints.clone();
                crate::opencode::Console::fill_missing(&mut endpoints);
                let expanded;
                let p = if endpoints != p.endpoints {
                    expanded = Provider {
                        endpoints,
                        ..p.clone()
                    };
                    &expanded
                } else {
                    p
                };
                for model in &p.models {
                    if kind.supports(p, model, configured) {
                        let id = format!("{}/{model}", p.id);
                        if !hidden.contains(&id) {
                            direct.push(id.clone());
                        }
                        available.insert(id);
                    }
                }
            }
            for &name in &order {
                if cfg.disabled_groups.contains(name) {
                    continue;
                }
                let saved = groups.display_members(cfg, name);
                let pick = cfg
                    .group_picks
                    .get(name)
                    .map(|m| saved.iter().position(|id| id == m).unwrap_or(0));
                let off = cfg.group_off.get(name);
                if saved.iter().zip(&groups.members[name]).enumerate().any(
                    |(index, (id, target))| {
                        let enabled = match pick {
                            Some(i) => i == index,
                            None => !off.is_some_and(|paused| paused.contains(id)),
                        };
                        enabled && available.contains(target)
                    },
                ) {
                    available.insert(format!("group/{name}"));
                }
            }
            let mut result = groups.listed_refs(cfg);
            result.retain(|id| {
                groups
                    .group_reference(cfg, id)
                    .is_some_and(|group| available.contains(&group))
            });
            result.extend(direct);
            result
        };
    Ok((
        menu(Kind::Image, &cfg.image_gen),
        menu(Kind::Video, &cfg.video_gen),
    ))
}

#[derive(Clone, Copy)]
struct Choice<'a> {
    public: &'a str,
    id: &'a str,
    group: bool,
    default: bool,
}

fn select<'a>(choices: &[Choice<'a>], requested: Option<&Value>) -> Option<Choice<'a>> {
    let name = match requested {
        None => "",
        Some(v) => v.as_str()?.trim(),
    };
    let selected = if name.is_empty() {
        choices.first().filter(|c| c.default)?
    } else if let Some(exact) = choices.iter().find(|c| c.public == name) {
        exact
    } else {
        let mut matches = choices.iter().filter(|c| {
            !c.group
                && !name.contains('/')
                && c.public.split_once('/').is_some_and(|(_, m)| m == name)
        });
        let first = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        first
    };
    Some(*selected)
}

pub(super) fn known(name: &str) -> bool {
    name == RESULT || Kind::parse(name).is_some()
}

pub(super) fn allowed(parts: &Parts, access: &Access) -> bool {
    !access.no_models() && access.server(IMAGE) && admin::source(parts).is_some()
}

pub(super) fn available(gw: &Gateway, parts: &Parts, access: &Access, cfg: &Settings) -> bool {
    allowed(parts, access)
        && [Kind::Image, Kind::Video]
            .iter()
            .any(|kind| !kind.choices(gw, access, cfg).is_empty())
}

fn tool_error(id: &Value, message: &str) -> Response {
    result(
        id,
        json!({"isError":true,"content":[{"type":"text","text":message}]}),
    )
}

fn base(parts: &Parts) -> String {
    // A LAN Host header is not a trusted destination for a bearer token.
    if admin::source(parts) == Some(Connection::Local)
        && let Some(host) = parts
            .headers
            .get(header::HOST)
            .and_then(|h| h.to_str().ok())
    {
        return format!("http://{host}");
    }
    String::new()
}

pub(super) async fn serve(
    gw: &Arc<Gateway>,
    parts: &Parts,
    access: &Arc<Access>,
    brand: &str,
    (method, mut params, id): (&str, Value, &Value),
    large: Option<Arc<OwnedSemaphorePermit>>,
) -> Response {
    let Some(cfg) = tool_settings(gw, false).await else {
        return failure(StatusCode::NOT_FOUND, "MCP router disabled");
    };
    let network = admin::source(parts) == Some(Connection::Network);
    if network && !cfg.share_lan || !access.can_publish(gw).await || gw.mcp.shutdown.is_cancelled()
    {
        return denied();
    }
    if cfg.image_gen == "off" {
        return failure(StatusCode::NOT_FOUND, "Generation disabled");
    }
    let local = builtin::local_owner(parts, access);
    match method {
        "initialize" => {
            return builtin::initialize(parts, &params, id, &format!("{brand}-image"), |_| {});
        }
        "ping" | "logging/setLevel" => return result(id, json!({})),
        "tools/list" => {
            let mut tools = Vec::new();
            for kind in [Kind::Image, Kind::Video] {
                let choices = kind.choices(gw, access, &cfg);
                if !choices.is_empty() {
                    tools.push(input::tool(kind, &choices, local));
                }
            }
            if !tools.is_empty() && access.tool(IMAGE, RESULT) {
                tools.push(input::result_tool());
            }
            return result(id, json!({"tools":tools}));
        }
        "magpie/media_model" | "crabforge/media_model" => {
            let selected = params
                .get("tool")
                .and_then(Value::as_str)
                .and_then(Kind::parse)
                .and_then(|kind| select(&kind.choices(gw, access, &cfg), params.get("model")));
            return match selected {
                Some(c) => result(id, json!({"model":c.public})),
                None => error(id, -32602, "Unavailable generation model"),
            };
        }
        "tools/call" => (),
        _ => return error(id, -32601, "Method not found"),
    }
    let Some(Value::Object(args)) = params.as_object_mut().and_then(|p| p.remove("arguments"))
    else {
        return error(id, -32602, "Expected tool arguments");
    };
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !known(name) {
        return error(id, -32602, "Unknown generation tool");
    }
    if !access.tool(IMAGE, name) {
        return denied();
    }
    let pending = gw.mcp.begin(request_key(access, parts, id));
    let call = async {
        let creating = Kind::parse(name);
        let mut background = None;
        let job = if let Some(kind) = creating {
            let choices = kind.choices(gw, access, &cfg);
            let Some(choice) = select(&choices, args.get("model")) else {
                return tool_error(id, "Choose an available generation model from tools/list");
            };
            let Some(held) = large.or_else(|| {
                gw.mcp
                    .capacity
                    .images
                    .clone()
                    .try_acquire_owned()
                    .ok()
                    .map(Arc::new)
            }) else {
                return failure(StatusCode::TOO_MANY_REQUESTS, "Generation busy");
            };
            let Some(job) = Job::new(kind, access, choice, &cfg) else {
                return error(id, -32603, "Job unavailable");
            };
            let (_, client) =
                crate::agents::client_by_path(parts.uri.path().trim_start_matches('/'));
            let caller = Caller::new(client.map(|(_, name)| name), &parts.headers, access.clone());
            let mut headers = HeaderMap::new();
            caller.set_response_headers(&mut headers);
            let work = Work {
                gw: gw.clone(),
                access: access.clone(),
                job: job.clone(),
                cfg,
                network,
                local,
                headers,
                agent: caller.agent,
                held,
            };
            // Keep cancellation attached to this POST until we have a job
            // ID to publish. Only then may work outlive the connection.
            let mut task = Box::pin(work.run(args));
            if !access.tool(IMAGE, RESULT) {
                task.await;
            } else if timeout(WAIT, &mut task).await.is_err() {
                background = Some(task);
            }
            job
        } else {
            let Some(key) = args
                .get("id")
                .and_then(Value::as_str)
                .filter(|_| args.len() == 1)
            else {
                return error(id, -32602, "Expected job ID");
            };
            let Some(job) = gw.mcp.media_jobs.find(key, access) else {
                return tool_error(id, "Unknown or expired generation job");
            };
            job.wait().await;
            job
        };
        if !job.current(gw, access, network).await {
            return denied();
        }
        let response = job.reply(id, base(parts), brand).await;
        if !job.current(gw, access, network).await {
            return denied();
        }
        // Publish only after the last await. Cancelled or rejected calls
        // must not detach work or evict another caller's retained results.
        if creating.is_some() && (background.is_some() || job.has_files()) {
            gw.mcp.monitor(&gw.root);
            gw.mcp.media_jobs.insert(job);
            if let Some(task) = background {
                tokio::spawn(task);
            }
        }
        response
    };
    tokio::select! {biased;
        _ = gw.mcp.shutdown.cancelled()=>error(id,-32800,"Gateway stopped"),
        _ = pending.cancelled()=>error(id,-32800,"Request cancelled"),
        response = call => response,
    }
}

struct Work {
    gw: Arc<Gateway>,
    access: Arc<Access>,
    job: Arc<Job>,
    cfg: Settings,
    network: bool,
    local: bool,
    headers: HeaderMap,
    agent: Option<std::borrow::Cow<'static, str>>,
    held: Arc<OwnedSemaphorePermit>,
}

impl Work {
    async fn run(self, args: nextjson::Map) {
        let watch = async {
            let policy = self.job.kind.policy(&self.cfg, self.network).bind(
                &self.cfg,
                None,
                Some(self.gw.routes[&self.job.route]),
            );
            loop {
                sleep(Duration::from_secs(5)).await;
                if !policy.current(&self.gw, &self.access).await {
                    break;
                }
            }
        };
        let output = tokio::select! {biased;
            _ = self.gw.mcp.shutdown.cancelled() => return,
            _ = self.job.cancel.cancelled() => return,
            _ = watch => {self.job.cancel.cancel(); return;},
            outcome = timeout(GENERATION_TIMEOUT,self.execute(args)) => match outcome {
                Ok(Ok(output)) => output,
                Ok(Err(_)) => Output::Failed("Generation failed or the route is no longer available"),
                Err(_) => Output::Failed("Generation timed out"),
            }
        };
        self.job.complete(output);
        self.gw.mcp.media_jobs.prune();
    }

    async fn execute(&self, args: nextjson::Map) -> Result<Output> {
        let kind = self.job.kind;
        let gw = &self.gw;
        let route = self.job.route.clone();
        let policy =
            kind.policy(&self.cfg, self.network)
                .bind(&self.cfg, None, Some(gw.routes[&route]));
        let local = self.local;
        let mask = self.access.masks(gw);
        let keep = self.held.clone();
        let Ok(Ok((path, bytes))) = tokio::task::spawn_blocking(move || {
            let _keep = keep;
            input::prepare(kind, route, args, local, mask)
        })
        .await
        else {
            return Ok(Output::Failed(
                "Invalid generation arguments or inaccessible reference image",
            ));
        };
        let mut caller = Caller::new(None, &self.headers, self.access.clone());
        caller.agent = self.agent.clone().or(Some("mcp/image".into()));
        caller.tool_policy = Some(policy);
        let slot = Arc::new(gw.slots.clone().try_acquire_owned()?);
        let mut served = None;
        let request = Inbound {
            api: Api::Chat(path),
            path_model: None,
            headers: &self.headers,
            bytes,
            ollama: None,
            origin: Origin::Builtin {
                gw,
                tried: None,
                served: &mut served,
            },
            parent_budget: None,
            web_only: false,
        };
        let response = Box::pin(forward(&caller, request, slot)).await;
        if !response.status().is_success() {
            return Ok(Output::Rejected(response.status()));
        }
        let target = served.context("No generation route")?;
        self.job.served(gw, target);
        let targets = [(target, None)];
        let policy = policy.with_results(&targets);
        ensure!(policy.current(gw, &self.access).await, "Generation revoked");
        let output = if kind == Kind::Image {
            let data = response
                .into_parts()
                .0
                .extensions
                .remove::<Images>()
                .context("Missing images")?;
            let data = Arc::into_inner(data.0).context("Shared image reply")?;
            files::images(gw, &self.access, policy, data).await?
        } else {
            let data = document(response, super::SMALL_FRAME).await?;
            let id = data
                .get("id")
                .and_then(Value::as_str)
                .context("Missing video ID")?;
            let mut status = data
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("queued")
                .to_owned();
            loop {
                match status.as_str() {
                    "completed" => break Output::Video(id.to_owned()),
                    "queued" | "pending" | "running" | "processing" | "in_progress" => (),
                    _ => anyhow::bail!("Video failed"),
                }
                sleep(Duration::from_secs(5)).await;
                let response = video::poll(gw, id, &self.access, &policy).await;
                if response.status() == StatusCode::TOO_MANY_REQUESTS {
                    let after = crate::gateway::rate_limit::retry_after(response.headers());
                    drop(response);
                    sleep(after.saturating_sub(Duration::from_secs(5))).await;
                    continue;
                }
                ensure!(response.status().is_success(), "Video status unavailable");
                status = document(response, super::SMALL_FRAME)
                    .await?
                    .get("status")
                    .and_then(Value::as_str)
                    .context("Missing status")?
                    .to_owned();
            }
        };
        ensure!(policy.current(gw, &self.access).await, "Generation revoked");
        Ok(output)
    }
}

#[derive(Clone)]
struct Images(Arc<Value>);

// Image data routinely exceeds the usage observer's JSON window. Parse it
// once, charge the reported usage and pass the decoded result in process.
pub(in crate::gateway) async fn measured_images(mut response: Response) -> Result<Response> {
    use crate::usage::tokens::AdapterUsage;
    let status = response.status();
    let usage = response.extensions_mut().remove::<AdapterUsage>();
    let data = document(response, vision::FRAME).await?;
    let usage = usage.unwrap_or_else(|| AdapterUsage::read(&data));
    let mut response = if usage.failed()
        || !data
            .get("data")
            .and_then(Value::as_array)
            .is_some_and(|rows| (1..=4).contains(&rows.len()))
    {
        StatusCode::BAD_GATEWAY.into_response()
    } else {
        let mut response = status.into_response();
        response.extensions_mut().insert(Images(Arc::new(data)));
        response
    };
    response.extensions_mut().insert(usage);
    Ok(response)
}

async fn document(response: Response, limit: usize) -> Result<Value> {
    let bytes = Limited::new(response.into_body(), limit)
        .collect()
        .await
        .map_err(|_| anyhow::anyhow!("Incomplete generation response"))?
        .to_bytes();
    tokio::task::spawn_blocking(move || crate::json::unique_object(&bytes))
        .await?
        .context("Invalid generation response")
}

pub(super) async fn download(
    gw: &Arc<Gateway>,
    parts: &Parts,
    access: &Arc<Access>,
    path: &str,
) -> Response {
    if parts.method != Method::GET {
        return failure(StatusCode::METHOD_NOT_ALLOWED, "GET required");
    }
    let missing = || failure(StatusCode::NOT_FOUND, "Unknown or expired image");
    let Some((id, index)) = path
        .split_once('/')
        .and_then(|(id, i)| Some((id, i.parse::<usize>().ok()?)))
    else {
        return missing();
    };
    let Some(job) = gw.mcp.media_jobs.find(id, access) else {
        return missing();
    };
    let network = admin::source(parts) == Some(Connection::Network);
    if !job.current(gw, access, network).await {
        return missing();
    }
    let Ok(slot) = gw.slots.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "Gateway busy");
    };
    let Some(file) = job.image(index) else {
        return missing();
    };
    file.stream(slot, job, gw.clone(), access.clone(), network)
}

pub(in crate::gateway) async fn video_allowed(
    gw: &Gateway,
    parts: &Parts,
    access: &Access,
    id: &str,
) -> bool {
    if !allowed(parts, access) {
        return false;
    }
    let Some(job) = gw.mcp.media_jobs.video(id, access) else {
        return false;
    };
    job.current(
        gw,
        access,
        admin::source(parts) == Some(Connection::Network),
    )
    .await
}
