use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use crabforge_core::webchat::{Browsers, Site};
use crabforge_core::{config, peer, service::Service};
use std::{collections::BTreeMap, net::SocketAddr, path::PathBuf};
mod agent;
mod agent_files;
mod backup_sync;
mod claude_plugins;
mod environment;
mod gateway_keys;
mod groups;
mod hooks;
mod instructions;
mod memory;
mod offline_agent;
mod plugin_bundles;
mod prices;
mod project_mcp;
mod provider_limits;
mod rules;
mod skills;
mod subscription_plugins;

#[derive(Parser)]
#[command(
    version,
    about = "Crabforge model gateway and authenticated QUIC tunnels"
)]
struct Args {
    /// Configuration directory (defaults to the user's com.blue.crabforge folder).
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Manage configured upstream providers.
    Provider {
        #[command(subcommand)]
        command: ProviderCommand,
    },
    /// Manage named gateway route groups.
    #[command(visible_alias = "groups")]
    Group {
        #[command(subcommand)]
        command: Option<GroupCommand>,
    },
    /// Manage local JavaScript routing strategies.
    RoutingPlugin {
        #[command(subcommand)]
        command: RoutingPluginCommand,
    },
    /// Synchronize portable gateway preferences.
    Settings {
        #[command(subcommand)]
        command: SettingsCommand,
    },
    /// Inspect, run, pause or remove a saved encrypted sync destination.
    SyncSchedule {
        #[arg(value_parser=["memory","groups","profiles","settings","agents","agent-files","mcp","providers","commands","subagents","rules","skills","plugins","hooks","environment","env","instructions","usage"])]
        section: String,
        #[arg(default_value="status",value_parser=["status","now","manual","3","15","30","60","off"])]
        action: String,
    },
    /// Preview or atomically import supported settings from a sealed encrypted backup.
    ImportBackup {
        file: PathBuf,
        /// Select a provider by ID. Repeat to import several. Defaults to all providers.
        #[arg(long = "provider")]
        providers: Vec<String>,
        /// Select a group by ID. Repeat to include nested groups. Defaults to all groups.
        #[arg(long = "group")]
        groups: Vec<String>,
        /// Read this provider's API key from the specified environment variable.
        #[arg(long = "key-env", value_parser = parse_key_env, value_name = "PROVIDER=VARIABLE")]
        key_envs: Vec<(String, String)>,
        /// Include gateway port, browser origins, equivalent models and the default first-content timeout.
        #[arg(long)]
        settings: bool,
        /// Import those settings without loading the backup's providers or groups.
        #[arg(long, conflicts_with_all = ["settings", "providers", "groups", "key_envs"])]
        settings_only: bool,
        /// Save the selected settings to Crabforge's data directory in one write.
        #[arg(long)]
        apply: bool,
    },
    /// Print the API endpoint presets as JSON.
    Catalog,
    /// List agent-specific API roots or sync connected clients' current models.
    Agents {
        #[command(subcommand)]
        command: Option<AgentsCommand>,
    },
    /// Read the managed block in an agent's project file, edit it or undo the last edit.
    ProjectInstructions {
        project: PathBuf,
        #[command(flatten)]
        edit: instructions::Edit,
    },
    /// Read, edit or restore a client's user instructions.
    #[command(mut_arg("agent", |arg| arg.value_parser(instructions::recipients())))]
    UserInstructions(instructions::Edit),
    /// Manage reusable Markdown sets and publish reviewed client instructions.
    InstructionSets {
        #[command(subcommand)]
        command: instructions::Command,
    },
    /// Preview or import backup instructions into a client's user profile.
    ImportBackupInstructions {
        file: PathBuf,
        /// Target client and source of the agent-specific additions.
        #[arg(long, value_parser = instructions::recipients())]
        agent: String,
        /// Select one set by ID. Defaults to all sets enabled for this agent in backup order.
        #[arg(long)]
        set: Option<String>,
        /// Require this revision when replacing an existing managed block.
        #[arg(long)]
        revision: Option<String>,
        /// Write the selected text to the managed block.
        #[arg(long)]
        apply: bool,
    },
    /// Search, create and edit local Agent memories.
    Memory {
        #[command(subcommand)]
        command: memory::Command,
    },
    /// Manage shared Markdown rules for Claude Code, Cline and Kiro CLI.
    Rules {
        #[command(subcommand)]
        command: rules::Command,
    },
    /// Import local skill folders and assign them to native agent profiles.
    Skills {
        #[command(subcommand)]
        command: skills::Command,
    },
    /// Manage shared variables for Claude Code, Codex and Pi.
    #[command(visible_alias = "env")]
    Environment {
        #[command(subcommand)]
        command: environment::Command,
    },
    /// Manage hook commands and their client assignments.
    Hooks {
        /// Manage assignments or native hooks in the selected project.
        #[arg(long, global = true)]
        project: Option<PathBuf>,
        #[command(subcommand)]
        command: hooks::Command,
    },
    /// Manage subagent definitions for native clients.
    Subagents {
        /// Publish in the selected project instead of the user profile.
        #[arg(long, global = true)]
        project: Option<PathBuf>,
        #[command(subcommand)]
        command: agent_files::Command,
    },
    /// Manage slash commands and prompt templates for native clients.
    Commands {
        #[command(subcommand)]
        command: agent_files::Command,
    },
    /// List installed Claude Code plugins and manage user or project enablement.
    ClaudePlugins {
        /// Manage plugin assignments in this project.
        #[arg(long, global = true)]
        project: Option<PathBuf>,
        #[command(subcommand)]
        command: claude_plugins::Command,
    },
    /// Preview and save plugin bundles in the shared library.
    PluginBundles {
        #[command(subcommand)]
        command: plugin_bundles::Command,
    },
    /// Register executable subscription providers and manage their accounts.
    SubscriptionPlugin {
        #[command(subcommand)]
        command: subscription_plugins::Command,
    },
    /// Discover recent local Claude Code, Codex, Grok Build, Oh My Pi and Pi sessions.
    Sessions {
        #[arg(long, value_enum)]
        agent: Option<SessionAgent>,
        #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u16).range(1..=500))]
        limit: u16,
    },
    /// Run a local MCP server over standard input and output.
    Mcp {
        #[command(subcommand)]
        command: memory::McpCommand,
    },
    /// Manage Antigravity's local batch tools for trusted workspaces.
    FastTools {
        #[command(subcommand)]
        command: FastTools,
    },
    /// Manage MCP servers in a project's native agent configuration.
    ProjectMcp {
        #[command(subcommand)]
        command: project_mcp::Command,
    },
    /// List Oh My Pi profiles, the active profile and each agent directory.
    OmpProfiles,
    /// Show role assignments and available models, set one role, or restore its previous value.
    OmpRoles {
        #[arg(long)]
        profile: Option<String>,
        #[arg(long, requires = "action")]
        role: Option<String>,
        #[arg(long, requires = "role", group = "action")]
        model: Option<String>,
        #[arg(long, requires = "role", group = "action")]
        reset: bool,
    },
    /// Refresh the selected Oh My Pi profile's model catalog and enabledModels.
    OmpSync {
        #[arg(long)]
        profile: Option<String>,
    },
    /// Show or select the gateway protocol for every chat model in an Oh My Pi profile.
    OmpProtocol {
        #[arg(long)]
        profile: Option<String>,
        #[arg(value_parser = ["auto", "openai-completions", "openai-responses", "anthropic-messages", "google-generative-ai"])]
        protocol: Option<String>,
    },
    /// Read or set the thinking level for sessions and single-model roles.
    OmpThinking {
        #[arg(long)]
        profile: Option<String>,
        #[arg(long)]
        session: Option<String>,
        #[arg(long, requires = "level")]
        role: Option<String>,
        #[arg(long, requires = "role")]
        level: Option<String>,
    },
    /// Read or change a profile's Oh My Pi advisor. Use inherit to reset a setting.
    OmpAdvisor {
        #[arg(long)]
        profile: Option<String>,
        #[arg(long, value_parser=["inherit", "off", "turn", "agent-end"])]
        review: Option<String>,
        #[arg(long, value_parser=["inherit", "off", "1", "3", "5", "strict"])]
        wait: Option<String>,
        #[arg(long, value_parser=["inherit", "nit", "concern", "blocker"])]
        wake: Option<String>,
    },
    /// Launch an installed client with a model from the running gateway.
    Agent {
        #[arg(value_enum)]
        client: agent::Agent,
        /// Gateway model ID. Omit for Antigravity CLI to use its own account.
        model: Option<String>,
        /// Use the saved gateway profile for agy, Claude Code, Codex, Gemini CLI, Grok Build or Qwen Code.
        #[arg(long, conflicts_with_all = ["model", "web_run"])]
        saved: bool,
        /// Oh My Pi profile, or with --saved a Codex name or Claude, Grok or Qwen settings path.
        #[arg(long)]
        profile: Option<String>,
        /// Use Codex's standalone web.run with the gateway for this launch.
        #[arg(long, value_name = "live|cached|off")]
        web_run: Option<crabforge_core::client_setup::CodexWebRun>,
        #[arg(last = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// Add or refresh Crabforge in a client's native configuration.
    ClientSetup {
        #[arg(value_parser = ["opencode", "codex", "claude", "dsh", "grok", "qwen", "antigravity", "agy", "gemini"])]
        client: String,
        /// Native settings file to update. Omit to use the client's user configuration.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Default catalog ID. For Antigravity, append :high or another starting effort.
        #[arg(long)]
        model: Option<String>,
        /// Choose an advertised reasoning level for the exact agy or Grok model ID.
        #[arg(long, requires = "model")]
        effort: Option<String>,
        /// Set standalone web.run in a Codex profile. Omit to preserve its setting.
        #[arg(long, value_name = "live|cached|off")]
        web_run: Option<crabforge_core::client_setup::CodexWebRun>,
    },
    /// Manage named model lists and defaults for multiple clients.
    Profile {
        #[command(subcommand)]
        command: ProfileCommand,
    },
    /// Run the Crabforge agent with a configured model or route group.
    LocalAgent {
        /// Configured provider/model or group/name.
        model: String,
        /// Message or /review <goal>. Omit for interactive mode. Use - to read one multiline message from stdin.
        prompt: Option<String>,
        /// Allow read-only tools in this directory.
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// Allow the model to load a skill from the Crabforge library.
        #[arg(long = "skill")]
        skills: Vec<String>,
        /// Allow /web <question> to send that question to this configured web model.
        #[arg(long)]
        web_model: Option<String>,
    },
    /// List model IDs from a provider's live catalog or its built-in list.
    Models {
        provider: String,
        /// Replace this provider's configured models and free flags with the current upstream catalog.
        #[arg(long)]
        sync: bool,
    },
    /// Inspect or edit the reasoning levels configured for a model.
    Model {
        #[command(subcommand)]
        command: ModelCommand,
    },
    /// Show the active settings, or validate and import a JSON file.
    Config { file: Option<PathBuf> },
    /// Show or change LAN sharing. Changes take effect at gateway restart.
    Sharing {
        #[arg(default_value="status", value_parser=["on","off","status"])]
        state: String,
        /// Replace the IP/CIDR allowlist. Use --allow all to clear it.
        #[arg(long = "allow", value_delimiter = ',')]
        allowed: Vec<String>,
    },
    /// Change MCP routing for authenticated clients and sync project assignments.
    McpRouter {
        #[arg(default_value="status",value_parser=["on","off","status"])]
        state: String,
        /// Select the tool catalog policy for clients without native search.
        #[arg(long, value_parser=["on-demand", "all"])]
        tools: Option<String>,
        /// Replace the local Sessions MCP allowlist (claude,codex,grok,omp,pi or none).
        #[arg(long, value_delimiter=',',value_parser=["claude","codex","grok","omp","pi","none"])]
        sessions: Vec<String>,
        /// Analyze images with auto, off or a qualified gateway model or group ID.
        #[arg(long)]
        vision: Option<String>,
        /// Default image generator. Use auto, a qualified model or group ID, or off to disable generation.
        #[arg(long)]
        image_gen: Option<String>,
        /// Default video generator. Use auto, a qualified model or group ID, or off.
        #[arg(long)]
        video_gen: Option<String>,
        /// Select auto, off, provider:ID, a qualified model or group ID, or search APIs (brave, tavily,
        /// exa, firecrawl, you, deepseek, ollama, volcengine, wsa, tinyfish, jina,
        /// contextdev, searxng). Use + to merge and comma to fall back, e.g. brave+exa,tavily.
        #[arg(long)]
        web_search: Option<String>,
        /// Use the search plan for eligible live conversation and Codex web.run queries.
        #[arg(long, value_parser = ["on", "off"])]
        search_all: Option<String>,
        /// Replace named search fallbacks. Repeat in priority order, or use none to clear.
        #[arg(long = "search-then", value_name = "PROVIDER|MODEL|GROUP|none")]
        searcher_then: Vec<String>,
        /// Use these APIs alongside provider search, e.g. brave+exa,tavily. Use none to clear.
        #[arg(long, value_name = "PLAN|none")]
        search_api_plan: Option<String>,
        /// Which backend to try first when both providers and APIs are configured.
        #[arg(long, value_parser = ["provider", "api"])]
        search_first: Option<String>,
        /// Default number of web search results (1–20).
        #[arg(long, value_parser=clap::value_parser!(u8).range(1..=20))]
        search_count: Option<u8>,
        /// Enable or pause an API, or set its key selection. Repeat for multiple changes.
        #[arg(long = "search-api", value_name = "API=on|off|rotate|order")]
        search_apis: Vec<String>,
    },
    /// Print the gateway API key for configuring an agent.
    Key,
    /// Issue and manage named client credentials and their access restrictions.
    GatewayKey {
        #[command(subcommand)]
        command: gateway_keys::Command,
    },
    /// Print this installation's stable, public libp2p identity.
    PeerId,
    /// Sign a short-lived set of gateway routes for an allowlisted client.
    PeerInvite {
        /// The client Peer ID, as printed by peer-id on that device.
        client: String,
        /// Full gateway address. Repeat for up to two direct routes and one circuit.
        #[arg(long = "address", value_name = "MULTIADDR")]
        addresses: Vec<String>,
        /// Seconds to allow new tunnel handshakes and reconnects.
        #[arg(long, default_value_t = 600, value_parser = clap::value_parser!(u32).range(1..=3600))]
        ttl: u32,
    },
    /// Verify a signed route with a live gateway without sending an API key.
    PeerCheck {
        /// Gateway Peer ID obtained independently of the invitation.
        gateway: String,
        /// Signed invitation, or - to read one line from stdin.
        #[arg(long)]
        invite: String,
    },
    /// Query supported providers and registered subscription pools for current quotas.
    Quota {
        /// Use the gateway's per-account JSON format.
        #[arg(long)]
        json: bool,
        #[arg(long, requires = "json")]
        provider: Option<String>,
    },
    /// List local subscription account IDs and key fingerprints for request pinning.
    Accounts {
        #[arg(long)]
        provider: Option<String>,
        #[arg(long,num_args=0..=1,default_missing_value="1",value_parser=["1","full"])]
        models: Option<String>,
    },
    /// Exchange encrypted daily usage and quota readings with WebDAV or S3.
    UsageSync(Box<backup_sync::UsageSync>),
    /// Show remaining allowance over time, grouped by provider and window.
    QuotaHistory {
        #[arg(long)]
        shared: bool,
    },
    /// Read gateway usage history or enable recording for the next start.
    Usage {
        #[arg(default_value="today", value_parser=["today","7d","30d","all","on","off"])]
        period: String,
        #[arg(long,value_parser=["device","model","account","key","gateway-key","client","session","route","day"],conflicts_with="csv")]
        by: Option<String>,
        /// Include downloaded usage. Supports device, model, client and day.
        #[arg(long, conflicts_with = "csv")]
        shared: bool,
        /// Export one row per upstream attempt.
        #[arg(long)]
        csv: bool,
    },
    /// Serve the configured HTTP and P2P endpoints until interrupted.
    Serve,
    /// Bind a local HTTP endpoint to a trusted remote peer over QUIC.
    Tunnel {
        /// Full gateway address, or its independently verified Peer ID with --invite.
        remote: String,
        /// Verify signed routes and reconnect until expiry. Use - to read from stdin.
        #[arg(long, conflicts_with = "relay_fallback")]
        invite: Option<String>,
        /// Relay circuit address for the same peer, tried if the direct QUIC dial fails.
        #[arg(long)]
        relay_fallback: Option<String>,
        #[arg(long, default_value = "127.0.0.1:3426")]
        listen: SocketAddr,
    },
    /// Open a provider website or configure a supported browser-backed model.
    Web {
        #[arg(value_parser = ["deepseek", "chatglm", "perplexity", "chatgpt", "doubao", "qwen", "yuanbao", "hunyuan"])]
        site: String,
        /// Sign in to the browser profile used by the site's gateway provider.
        #[arg(long)]
        login: bool,
        /// Add this site's default provider to the gateway configuration.
        #[arg(long, conflicts_with = "login")]
        register: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum SessionAgent {
    Claude,
    Codex,
    Grok,
    Omp,
    Pi,
}

#[derive(clap::Subcommand)]
enum AgentsCommand {
    /// Show or set the gateway model or group for built-in Antigravity CLI subagents.
    AgySubagent {
        #[arg(conflicts_with = "clear")]
        model: Option<String>,
        /// Keep the model requested by agy.
        #[arg(long)]
        clear: bool,
    },
    /// Preview or merge current model selections for connected gateway clients.
    Sync(Box<backup_sync::Sync>),
    /// Preview or merge supported preferences in existing Claude Code, Codex and Pi settings.
    SyncSettings(Box<backup_sync::Sync>),
    /// Restore the settings file from before the last sync if it is still unchanged.
    UndoSettings {
        #[arg(value_parser=["claude","codex","pi"])]
        agent: String,
    },
}

#[derive(clap::Subcommand)]
enum SettingsCommand {
    /// Preview or apply an encrypted merge of routing, media and search defaults.
    Sync(Box<backup_sync::Sync>),
}

#[derive(clap::Subcommand)]
enum ProfileCommand {
    /// Print the saved profiles as JSON.
    List,
    /// Preview or merge saved client model lists with an encrypted backup.
    Sync(Box<backup_sync::Sync>),
    /// Repeat --client client=provider/model to add models. The first is the default.
    Save {
        name: String,
        #[arg(long = "client", required = true)]
        clients: Vec<String>,
    },
    /// Apply all client selections to their native files.
    Use { name: String },
    /// Delete a saved profile. Native files retain their current settings.
    Remove { name: String },
}

#[derive(clap::Args)]
struct ModelLimit {
    /// Provider/model or a quoted provider/* default.
    id: String,
    /// Token count. Suffixes k and m use decimal units.
    #[arg(conflicts_with="reset",value_parser=config::parse_limit)]
    tokens: Option<u32>,
    #[arg(long)]
    reset: bool,
}

#[derive(clap::Subcommand)]
enum ModelCommand {
    /// Advertise Fast on a compatible HTTP model without changing its default speed.
    FastOffered {
        model: String,
        #[arg(value_parser = ["on", "off"])]
        value: Option<String>,
    },
    /// Show or set the speed for direct requests. An agent's own choice takes priority.
    Tier {
        model: String,
        #[arg(conflicts_with = "reset", value_name = "fast|ultrafast|usual")]
        tier: Option<String>,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        reset: bool,
    },
    /// Show a model's API or set several models to chat, responses, anthropic, gemini, decide or auto.
    Api {
        #[arg(required=true, num_args=1.., value_name="PROVIDER/MODEL ... [API]")]
        values: Vec<String>,
        #[arg(long)]
        reset: bool,
    },
    /// List saved model APIs, or all API choices for a provider.
    Apis { provider: Option<String> },
    /// Show or change a model's local catalog ID. Reset restores the provider's original ID.
    Id {
        model: String,
        #[arg(conflicts_with = "reset")]
        id: Option<String>,
        #[arg(long)]
        reset: bool,
    },
    /// List local catalog IDs and their original provider IDs.
    Ids,
    /// Show, set or reset the name sent to an HTTP provider. Use provider/* for all models.
    #[command(alias = "upstream")]
    Wire {
        model: String,
        #[arg(conflicts_with = "reset")]
        name: Option<String>,
        #[arg(long)]
        reset: bool,
    },
    /// List configured upstream model names, including provider defaults.
    Wires,
    /// Group usage under a common model name, without changing routing or prices.
    Alias {
        model: String,
        #[arg(conflicts_with = "reset")]
        target: Option<String>,
        #[arg(long)]
        reset: bool,
    },
    /// List the configured usage aliases.
    Aliases,
    /// Show, set or reset the model's context window.
    Context(ModelLimit),
    /// Show, set or reset the model's maximum reply length.
    Output(ModelLimit),
    /// Replace a client's advertised windows with [MODEL=]TOKENS entries, or clear with off.
    Window { agent: String, values: Vec<String> },
    /// Set a compaction threshold on a model, provider/* or group/name.
    CompactAt(ModelLimit),
    /// Show or set the shared or client-specific policy. Use every to restore inheritance.
    Compact {
        #[arg(value_name = "CLIENT_OR_POLICY")]
        target: Option<String>,
        #[arg(value_name = "on|off|window|TOKENS|every")]
        policy: Option<String>,
    },
    /// Set the percentage of the compaction window (1–100, or default).
    CompactPct {
        agent: String,
        percent: Option<String>,
    },
    /// Show, set or clear USD rates per million tokens for an upstream provider/model.
    Price {
        id: String,
        /// Input, output, cache read, cache write and optional one-hour write rates.
        #[arg(conflicts_with_all = ["input", "clear"], value_name = "IN,OUT,READ,WRITE[,WRITE_1H]")]
        rates: Option<String>,
        /// Replace long-context rates above each threshold, e.g. --tier 272k 20,75,2,25.
        #[arg(long, num_args = 2, value_names = ["ABOVE", "RATES"], action = clap::ArgAction::Append, conflicts_with = "clear")]
        tier: Vec<String>,
        #[arg(long, requires = "output", conflicts_with = "clear")]
        input: Option<f64>,
        #[arg(long, requires = "input")]
        output: Option<f64>,
        #[arg(long, requires = "input")]
        cache_read: Option<f64>,
        #[arg(long, requires = "input")]
        cache_write: Option<f64>,
        #[arg(long, requires = "input")]
        cache_write_1h: Option<f64>,
        #[arg(long, visible_alias = "reset")]
        clear: bool,
    },
    /// List manual token price overrides in USD per million tokens.
    Prices,
    /// Register a downloaded GGUF and start its local inference server on demand.
    Import {
        provider: String,
        model: String,
        file: PathBuf,
    },
    /// Convert a downloaded Hugging Face Safetensors checkpoint and register its GGUF.
    ImportHf {
        provider: String,
        model: String,
        directory: PathBuf,
        output: PathBuf,
        /// Path to an installed llama.cpp convert_hf_to_gguf.py script.
        #[arg(long)]
        converter: PathBuf,
        /// Python interpreter with the converter's dependencies installed.
        #[arg(long, default_value = "python")]
        python: PathBuf,
    },
    /// Show or set reasoning levels for a provider/model ID.
    Spec {
        id: String,
        /// Comma-separated levels, or auto to clear the custom list.
        #[arg(long)]
        reasoning: Option<String>,
    },
}

impl From<SessionAgent> for crabforge_core::agents::NativeAgent {
    fn from(agent: SessionAgent) -> Self {
        match agent {
            SessionAgent::Claude => Self::Claude,
            SessionAgent::Codex => Self::Codex,
            SessionAgent::Grok => Self::Grok,
            SessionAgent::Omp => Self::Omp,
            SessionAgent::Pi => Self::Pi,
        }
    }
}

#[derive(Subcommand)]
enum ProviderCommand {
    /// Merge API provider catalogs with an encrypted backup. New providers start disabled.
    Sync(Box<backup_sync::Sync>),
    #[command(flatten)]
    Limits(provider_limits::Command),
    /// Show or update the provider multiplier and ordered UTC rate windows (JSON array).
    Rates {
        id: String,
        #[arg(long, conflicts_with = "reset")]
        rate: Option<f64>,
        #[arg(long, conflicts_with = "reset", value_name = "FILE")]
        windows: Option<PathBuf>,
        #[arg(long)]
        reset: bool,
    },
    /// Preview provider settings from a sealed encrypted backup, or add them with --apply.
    ImportBackup {
        file: PathBuf,
        /// Select a provider by ID. Repeat to import several. Defaults to all providers.
        #[arg(long = "provider")]
        providers: Vec<String>,
        /// Read this provider's API key from the specified environment variable.
        #[arg(long = "key-env", value_parser = parse_key_env, value_name = "PROVIDER=VARIABLE")]
        key_envs: Vec<(String, String)>,
        /// Save the selected settings to Crabforge's data directory.
        #[arg(long)]
        apply: bool,
    },
    /// Rename a provider and migrate its saved model references.
    Rename { from: String, to: String },
    /// Refresh a provider directory and apply the saved model inclusion rules.
    Refresh { id: String },
    /// Read provider allowance windows. Use search:tavily for the active Tavily API keys.
    Usage { id: String },
    /// Set the model directory interval, such as 10m, 6h, 1d or off.
    RefreshEvery { id: String, interval: String },
    /// Set glob or re: rules for newly listed models. Omit patterns to clear.
    AutoInclude { id: String, patterns: Vec<String> },
    /// Show or replace the ordered fallback models and groups. Use none to clear.
    Fallback { id: String, targets: Vec<String> },
    /// Set fallback-for-others=yes|no, search=yes|no, native-fetch=yes|no, patience=SECONDS or concurrency=N.
    Set {
        id: String,
        #[arg(value_parser = parse_provider_setting)]
        setting: ProviderSetting,
    },
}

#[derive(Clone)]
enum ProviderSetting {
    FallbackForOthers(bool),
    NativeFetch(bool),
    Search(bool),
    Patience(i32),
    Concurrency(Option<u16>),
}

fn print_model_apis(cfg: &config::Config, models: &[String]) -> Result<()> {
    let native = crabforge_core::gateway::native_protocols(cfg, &cfg.resolved_groups())?;
    let mut rows = BTreeMap::new();
    for id in models {
        let (name, model) = id.split_once('/').context("expected provider/model")?;
        let p = cfg
            .providers
            .iter()
            .find(|p| p.id == name)
            .context("unknown provider")?;
        let selected = p.model_apis.get(model);
        let preferred = native.get(id).and_then(|info| info.preferred_api());
        rows.insert(
            id,
            nextjson::json!({"api":selected,"preferred":preferred,"choices":p.api_choices()}),
        );
    }
    println!(
        "{}",
        nextjson::to_string_pretty(&rows).map_err(anyhow::Error::msg)?
    );
    Ok(())
}

fn parse_key_env(input: &str) -> Result<(String, String), String> {
    input
        .split_once('=')
        .filter(|(provider, variable)| !provider.is_empty() && !variable.is_empty())
        .map(|(provider, variable)| (provider.to_owned(), variable.to_owned()))
        .ok_or_else(|| "expected PROVIDER=VARIABLE".into())
}

fn key_env_map(entries: Vec<(String, String)>) -> Result<BTreeMap<String, String>> {
    let count = entries.len();
    let map: BTreeMap<_, _> = entries.into_iter().collect();
    ensure!(
        map.len() == count,
        "specify one key environment variable per provider"
    );
    Ok(map)
}

fn backup_passphrase() -> Result<zeroize::Zeroizing<String>> {
    use std::io::{BufRead, IsTerminal, Read, stdin};
    const MAX_PASSPHRASE: u64 = 16 * 1024;
    if stdin().is_terminal() {
        return Ok(zeroize::Zeroizing::new(rpassword::prompt_password(
            "encrypted backup passphrase: ",
        )?));
    }
    let mut line = zeroize::Zeroizing::new(String::new());
    stdin()
        .lock()
        .take(MAX_PASSPHRASE + 1)
        .read_line(&mut line)?;
    ensure!(
        line.len() as u64 <= MAX_PASSPHRASE,
        "encrypted backup passphrase is too long"
    );
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    Ok(line)
}

fn parse_provider_setting(input: &str) -> Result<ProviderSetting, String> {
    match input.split_once('=') {
        Some(("concurrency" | "max-concurrency", value)) => {
            provider_limits::setting(value).map(|n| ProviderSetting::Concurrency(n.0))
        }
        Some((key @ ("fallback-for-others" | "native-fetch" | "search"), value)) => {
            let enabled = match value.to_ascii_lowercase().as_str() {
                "yes" | "on" => true,
                "no" | "off" => false,
                _ => return Err(format!("expected {key}=yes|no")),
            };
            Ok(match key {
                "native-fetch" => ProviderSetting::NativeFetch(enabled),
                "search" => ProviderSetting::Search(enabled),
                _ => ProviderSetting::FallbackForOthers(enabled),
            })
        },
        Some(("patience", value)) => value
            .parse::<i32>()
            .ok()
            .filter(|seconds| (-1..=240).contains(seconds))
            .map(ProviderSetting::Patience)
            .ok_or_else(|| "patience must be between -1 and 240 seconds".into()),
        _ => Err("expected fallback-for-others=yes|no, search=yes|no, native-fetch=yes|no, patience=SECONDS or concurrency=N".into()),
    }
}

#[derive(Subcommand)]
enum RoutingPluginCommand {
    /// Validate and install or replace a self-contained ES module.
    Install {
        id: String,
        file: PathBuf,
        #[arg(long)]
        options: Option<PathBuf>,
    },
    List,
    On {
        id: String,
    },
    Off {
        id: String,
    },
    Remove {
        id: String,
    },
}

#[derive(Subcommand)]
enum GroupCommand {
    List,
    /// Show or change the group speed. A member's usual speed follows the client, reset inherits the group.
    Tier {
        id: String,
        #[arg(conflicts_with = "reset", value_name = "fast|ultrafast|usual")]
        tier: Option<String>,
        #[arg(long)]
        member: Option<String>,
        #[arg(long)]
        reset: bool,
    },
    /// Preview routing templates using the current catalog, including unavailable choices.
    Templates,
    /// Create a group that follows a routing template until its routing is edited.
    Template {
        #[arg(value_parser=["smart","thrifty","steady","plan","fast","even"])]
        kind: String,
        name: Vec<String>,
    },
    /// Print this group's portable backup routing-group JSON.
    Share {
        id: String,
    },
    /// Import a shared group from a UTF-8 file or from standard input.
    Import {
        file: Option<PathBuf>,
        #[arg(long)]
        replace: bool,
    },
    /// Preview routing groups from a sealed encrypted backup, or add them with --apply.
    ImportBackup {
        file: PathBuf,
        /// Select a group by ID. Repeat to include nested groups. Defaults to all groups.
        #[arg(long = "group")]
        groups: Vec<String>,
        /// Save the selected groups to Crabforge's data directory.
        #[arg(long)]
        apply: bool,
    },
    /// Show one group's address, strategy, members, note and parent groups.
    Show {
        id: String,
    },
    #[command(external_subcommand)]
    ByName(Vec<String>),
    /// Switch a saved group on or off across the gateway and agent catalogs.
    Switch {
        id: String,
        #[arg(value_parser=["on","off"])]
        mode: String,
    },
    /// Switch a member on or off while preserving its position and weight.
    Member {
        id: String,
        member: String,
        #[arg(value_parser=["on","off"])]
        mode: String,
    },
    /// Duplicate a route group, including its routing strategy and selected member.
    #[command(visible_alias = "duplicate")]
    Copy {
        from: String,
        name: Vec<String>,
    },
    /// List these groups first, preserving the relative order of other visible groups.
    Order {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Put these members first in a pattern group. Omit members to restore catalog order.
    Place {
        id: String,
        members: Vec<String>,
    },
    /// Switch the selected member of an existing manual group, including while serving.
    Pick {
        id: String,
        member: String,
    },
    /// Rename a group, preserving its previous address and updating parent groups.
    Rename {
        from: String,
        to: String,
    },
    /// Enable or disable groups discovered across configured providers.
    Auto {
        #[arg(value_parser=["on","off"])]
        mode: String,
    },
    /// Restore a removed automatic group when its providers are available.
    Restore {
        id: String,
    },
    /// Set the gateway's default retry patience in seconds. Use -1 to disable or 0 for 60 seconds.
    DefaultPatience {
        #[arg(allow_negative_numbers = true)]
        seconds: i32,
    },
    /// Set the shared classifier timeout in seconds. Use 0 for 15 seconds.
    ClassifyTimeout {
        #[arg(value_parser = clap::value_parser!(i32).range(0..=60))]
        seconds: i32,
    },
    /// Show routing rules as JSON, or replace them from a file. Use - for standard input.
    Rules {
        id: String,
        file: Option<PathBuf>,
    },
    /// Create or update a group with explicit IDs, glob patterns, re: expressions or free: rules.
    Set {
        id: String,
        #[arg(required_unless_present_any = ["context","compact"])]
        members: Vec<String>,
        /// Advertised window for clients. Omit members to change the window alone.
        #[arg(long, value_name = "largest|smallest|TOKENS")]
        context: Option<config::GroupContext>,
        /// Compaction threshold for Codex and Claude Code. Use default to inherit.
        #[arg(long, value_name = "TOKENS|default",value_parser=prices::threshold)]
        compact: Option<u32>,
        /// Set the group's one-line note (up to 200 characters). Use --note= to clear it.
        #[arg(long)]
        note: Option<String>,
        /// Wait this many seconds for streamed content before trying another member. Use 0 to inherit or -1 to wait.
        #[arg(long, allow_negative_numbers = true)]
        first_content: Option<i32>,
        /// Retry temporarily busy members for this many seconds. Use 0 to inherit or -1 to disable.
        #[arg(long, allow_negative_numbers = true)]
        patience: Option<i32>,
        /// List the group's direct models in client catalogs (yes or no).
        #[arg(long, value_parser=["yes", "no"])]
        listed: Option<String>,
        #[arg(long)]
        rotate: bool,
        /// Rank compatible members by quota, price, context size or recent streaming speed.
        #[arg(long, visible_alias="rank", value_name="smart|usage|pace|drain|pace-drain|cheap|free|expiring|free-cheap|small|fast|PLUGIN/NAME", conflicts_with_all=["rotate", "manual", "pick", "weighted", "weight"])]
        quota: Option<config::GroupStrategy>,
        /// Bind the conversation to the model and account that answered it.
        #[arg(long, visible_alias="affinity", value_name="off|turn|auto|session|strict", value_parser=config::GroupAffinity::parse)]
        stays: Option<config::GroupAffinity>,
        /// Resume weighted routing with the saved weights, defaulting to one per member.
        #[arg(long, conflicts_with_all=["rotate", "manual", "pick"])]
        weighted: bool,
        /// Resume manual selection, using the last pick if it is still a member.
        #[arg(long, conflicts_with_all=["rotate", "weight", "pick"])]
        manual: bool,
        /// Route only to this member, including when it fails or lacks the requested protocol.
        #[arg(long, conflicts_with_all=["rotate", "weight"], value_name="MEMBER")]
        pick: Option<String>,
        /// Use smooth weighted round robin. Repeat for each override; unlisted members weigh one.
        #[arg(long, conflicts_with="rotate", value_name="PROVIDER/MODEL=WEIGHT", value_parser=parse_weight)]
        weight: Vec<(String, u32)>,
    },
    Remove {
        id: String,
    },
}

fn read_invitation(value: String) -> Result<String> {
    use std::io::{BufRead, Read};
    if value != "-" {
        return Ok(value);
    }
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .take((peer::invite::MAX_INVITE + 2) as u64)
        .read_line(&mut line)
        .context("read peer invitation from stdin")?;
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    ensure!(!line.is_empty(), "missing peer invitation on stdin");
    Ok(line)
}

fn parse_weight(input: &str) -> Result<(String, u32), String> {
    let (id, value) = input
        .rsplit_once('=')
        .ok_or("expected provider/model=weight")?;
    let weight = value
        .parse::<u32>()
        .ok()
        .filter(|w| (1..=config::MAX_MEMBER_WEIGHT).contains(w))
        .ok_or_else(|| format!("weight must be between 1 and {}", config::MAX_MEMBER_WEIGHT))?;
    Ok((id.to_owned(), weight))
}

#[derive(Subcommand)]
enum FastTools {
    /// Show whether the shared Antigravity plugin is installed.
    Status,
    /// Enable workspace reads, edits, shell checks and the SessionStart hook.
    On,
    /// Remove the unmodified Crabforge plugin.
    Off,
    /// Serve the tools over local standard input and output.
    Mcp,
    /// Write the workspace summary for Antigravity's SessionStart hook.
    SessionStart,
}

pub fn run() -> Result<()> {
    // Both generated Clap parsers and nested gateway dispatch can exhaust the
    // 1 MiB Windows entry stack. Run them sequentially on the same stack.
    #[cfg(windows)]
    return std::thread::Builder::new()
        .name("crabforge-cli".into())
        .stack_size(4 * 1024 * 1024)
        .spawn(|| dispatch(Args::parse()))?
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    #[cfg(not(windows))]
    dispatch(Args::parse())
}

#[tokio::main(flavor = "current_thread")]
async fn dispatch(args: Args) -> Result<()> {
    let dir = match args.data_dir {
        Some(p) => p,
        None => config::data_dir()?,
    };
    match args.command {
        Command::Settings {
            command: SettingsCommand::Sync(sync),
        } => sync.execute(&dir, crabforge_core::backup_sync::Section::Settings)?,
        Command::SyncSchedule { section, action } => {
            let section = crabforge_core::backup_sync::Section::parse(&section)?;
            let status =
                tokio::task::spawn_blocking(move || section.manage(&dir, &action, None)).await??;
            println!("{status}");
        }
        Command::ImportBackup {
            file,
            providers,
            groups,
            key_envs,
            settings,
            settings_only,
            apply,
        } => {
            let key_envs = key_env_map(key_envs)?;
            let passphrase = backup_passphrase()?;
            let settings = match (settings, settings_only) {
                (_, true) => config::BackupSettingsMode::Only,
                (true, false) => config::BackupSettingsMode::Include,
                (false, false) => config::BackupSettingsMode::Skip,
            };
            let report = config::import_backup(
                &dir,
                &file,
                &passphrase,
                config::BackupImportOptions {
                    providers: &providers,
                    groups: &groups,
                    key_envs: &key_envs,
                    settings,
                    apply,
                },
            )?;
            println!(
                "{}",
                nextjson::to_string_pretty(&report).map_err(anyhow::Error::msg)?
            );
        }
        Command::Provider {
            command: ProviderCommand::Sync(sync),
        } => sync.execute(&dir, crabforge_core::backup_sync::Section::Providers)?,
        Command::Provider {
            command: ProviderCommand::Limits(command),
        } => provider_limits::run(&dir, command)?,
        Command::Provider {
            command:
                ProviderCommand::ImportBackup {
                    file,
                    providers,
                    key_envs,
                    apply,
                },
        } => {
            let key_envs = key_env_map(key_envs)?;
            let passphrase = backup_passphrase()?;
            let report = config::import_backup_providers(
                &dir,
                &file,
                &passphrase,
                &providers,
                &key_envs,
                apply,
            )?;
            println!(
                "{}",
                nextjson::to_string_pretty(&report).map_err(anyhow::Error::msg)?
            );
        }
        Command::Provider {
            command: ProviderCommand::Rename { from, to },
        } => {
            config::rename_provider(&dir, &config::snapshot(&dir)?, &from, &to)?;
        }
        Command::Provider {
            command: ProviderCommand::Refresh { id },
        } => {
            let result = crabforge_core::catalog::refresh_provider(&dir, &id).await?;
            println!(
                "{}",
                nextjson::to_string_pretty(&result).map_err(anyhow::Error::msg)?
            );
        }
        Command::Accounts { provider, models } => {
            println!(
                "{}",
                crabforge_core::gateway::local_directory(
                    &dir,
                    false,
                    provider,
                    models.map(|v| v == "full")
                )
                .await?
            );
        }
        Command::Quota {
            json: true,
            provider,
        } => {
            println!(
                "{}",
                crabforge_core::gateway::local_directory(&dir, true, provider, None).await?
            );
        }
        Command::Quota { json: false, .. } => {
            let reports = crabforge_core::usage::overview(&dir).await?;
            println!(
                "{}",
                nextjson::to_string_pretty(&reports).map_err(anyhow::Error::msg)?
            );
        }
        Command::UsageSync(sync) => sync.execute(&dir)?,
        Command::QuotaHistory { shared } => println!(
            "{}",
            crabforge_core::usage::history::quota_history(&dir, shared)?
        ),
        Command::Usage {
            period,
            by,
            csv,
            shared,
        } => {
            use crabforge_core::usage::history;
            let days = match period.as_str() {
                "on" | "off" => {
                    ensure!(
                        by.is_none() && !csv && !shared,
                        "usage on/off does not take report options"
                    );
                    let before = config::snapshot(&dir)?;
                    let mut cfg = config::Config::parse(&before)?;
                    cfg.usage_history = period == "on";
                    config::save(&dir, &before, &cfg.to_json()?)?;
                    println!("Usage history {period} on the next gateway start");
                    return Ok(());
                }
                "today" => 1,
                "7d" => 7,
                _ => 30,
            };
            if csv {
                let skipped = history::csv(&dir, days, std::io::stdout().lock())?;
                if skipped > 0 {
                    eprintln!("Skipped {skipped} incomplete usage records");
                }
            } else {
                let report = history::report_with_shared(
                    &dir,
                    days,
                    by.as_deref().unwrap_or("model"),
                    shared,
                )?;
                println!(
                    "{}",
                    nextjson::to_string_pretty(&report).map_err(anyhow::Error::msg)?
                );
            }
        }
        Command::Provider {
            command: ProviderCommand::Usage { id },
        } => {
            let report = crabforge_core::usage::provider(&dir, &id).await?;
            println!(
                "{}",
                nextjson::to_string_pretty(&report).map_err(anyhow::Error::msg)?
            );
        }
        Command::Provider {
            command:
                command @ (ProviderCommand::RefreshEvery { .. } | ProviderCommand::AutoInclude { .. }),
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let id = match &command {
                ProviderCommand::RefreshEvery { id, .. }
                | ProviderCommand::AutoInclude { id, .. } => id,
                _ => unreachable!(),
            };
            let provider = cfg
                .providers
                .iter_mut()
                .find(|p| &p.id == id)
                .context("provider not found")?;
            match command {
                ProviderCommand::RefreshEvery { interval, .. } => provider.refresh_every = interval,
                ProviderCommand::AutoInclude { patterns, .. } => provider.auto_include = patterns,
                _ => unreachable!(),
            }
            config::save(&dir, &previous, &cfg.to_json()?)?;
        }
        Command::Provider {
            command: ProviderCommand::Fallback { id, targets },
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let index = cfg
                .providers
                .iter()
                .position(|p| p.id == id)
                .context("unknown provider")?;
            if !targets.is_empty() {
                let resolved = cfg.resolved_groups();
                let known: std::collections::HashSet<_> =
                    cfg.agent_model_ids(&resolved).into_iter().collect();
                let mut fallback = Vec::new();
                if targets != ["none"] {
                    for target in targets {
                        let target = target.trim();
                        ensure!(
                            known.contains(target)
                                || resolved.group_reference(&cfg, target).is_some()
                                || cfg.renamed_model(target).is_some()
                                || cfg.auto_stand_in(target).is_some(),
                            "unknown fallback model or group {target:?}"
                        );
                        if !fallback.iter().any(|id| id == target) {
                            fallback.push(target.to_owned());
                        }
                    }
                }
                cfg.providers[index].fallback = fallback;
                config::save(&dir, &previous, &cfg.to_json()?)?;
            }
            println!(
                "{}",
                nextjson::to_string(&cfg.providers[index].fallback).map_err(anyhow::Error::msg)?
            );
        }
        Command::Provider {
            command:
                ProviderCommand::Rates {
                    id,
                    rate,
                    windows,
                    reset,
                },
        } => prices::provider(&dir, &id, rate, windows, reset)?,
        Command::Provider {
            command: ProviderCommand::Set { id, setting },
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let provider = cfg
                .providers
                .iter_mut()
                .find(|p| p.id == id)
                .context("unknown provider")?;
            match setting {
                ProviderSetting::FallbackForOthers(allow) => provider.no_stand_in = !allow,
                ProviderSetting::NativeFetch(allow) => provider.native_fetch = allow,
                ProviderSetting::Search(enabled) => provider.searches = enabled,
                ProviderSetting::Patience(seconds) => provider.patience = seconds,
                ProviderSetting::Concurrency(n) => provider.max_concurrency = n,
            }
            config::save(&dir, &previous, &cfg.to_json()?)?;
        }
        Command::RoutingPlugin { command } => {
            use RoutingPluginCommand::*;
            use crabforge_core::routing_plugins as plugins;
            match command {
                Install { id, file, options } => {
                    plugins::install(&dir, &id, &file, options.as_deref())?
                }
                List => (),
                On { id } => plugins::change(&dir, &id, Some(true))?,
                Off { id } => plugins::change(&dir, &id, Some(false))?,
                Remove { id } => plugins::change(&dir, &id, None)?,
            }
            println!(
                "{}",
                nextjson::to_string_pretty(&plugins::inventory(&dir)?)
                    .map_err(anyhow::Error::msg)?
            );
        }
        Command::Group { command } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            match command.unwrap_or(GroupCommand::List) {
                GroupCommand::Tier {
                    id,
                    tier,
                    member,
                    reset,
                } => {
                    let name = id.strip_prefix("group/").unwrap_or(&id);
                    ensure!(cfg.groups.contains_key(name), "unknown group {name}");
                    if tier.is_some() || reset {
                        cfg.set_group_tier(name, member.as_deref(), tier.as_deref())?;
                        config::save(&dir, &previous, &cfg.to_json()?)?;
                    }
                    let policy = cfg.group_tiers.get(name).cloned().unwrap_or_default();
                    println!(
                        "{}",
                        nextjson::to_string_pretty(&policy).map_err(anyhow::Error::msg)?
                    );
                }
                GroupCommand::Templates => {
                    println!(
                        "{}",
                        nextjson::to_string_pretty(&cfg.routing_templates())
                            .map_err(anyhow::Error::msg)?
                    );
                }
                GroupCommand::Template { kind, name } => {
                    let id = cfg.add_template(&kind, &name.join(" "))?;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                    println!("{} (group/{id})", cfg.group_labels[&id]);
                }
                GroupCommand::ImportBackup {
                    file,
                    groups,
                    apply,
                } => {
                    let passphrase = backup_passphrase()?;
                    let report = config::import_backup_groups(
                        &dir,
                        &previous,
                        &file,
                        &passphrase,
                        &groups,
                        apply,
                    )?;
                    println!(
                        "{}",
                        nextjson::to_string_pretty(&report).map_err(anyhow::Error::msg)?
                    );
                }
                GroupCommand::Share { id } => println!("{}", cfg.share_group(&id)?),
                GroupCommand::Import { file, replace } => {
                    let text = groups::read_definition(file)?;
                    let (modified, report) = cfg.import_group(&text, replace)?;
                    config::save(&dir, &previous, &modified.to_json()?)?;
                    println!(
                        "{}",
                        nextjson::to_string(&report).map_err(anyhow::Error::msg)?
                    );
                }
                GroupCommand::Show { id } => groups::show(&cfg, &id)?,
                GroupCommand::Rules { id, file } => {
                    let id = cfg.group_name(&id);
                    ensure!(
                        cfg.groups.contains_key(&id),
                        "unknown saved route group {id}"
                    );
                    if let Some(file) = file {
                        let text = groups::read_definition(Some(file))?;
                        let definition: nextjson::Value =
                            nextjson::from_str(&text).map_err(anyhow::Error::msg)?;
                        let rules = if definition.is_array() {
                            nextjson::from_value(definition).map_err(anyhow::Error::msg)?
                        } else {
                            let definition: config::RuleSet =
                                nextjson::from_value(definition).map_err(anyhow::Error::msg)?;
                            cfg.group_classifiers.remove(&id);
                            if !definition.classifiers.is_empty() {
                                cfg.group_classifiers
                                    .insert(id.clone(), definition.classifiers);
                            }
                            definition.rules
                        };
                        if rules.is_empty() {
                            cfg.group_rules.remove(&id);
                        } else {
                            cfg.group_rules.insert(id, rules);
                        }
                        config::save(&dir, &previous, &cfg.to_json()?)?;
                    } else {
                        let rules = cfg.group_rules.get(&id).map_or(&[][..], Vec::as_slice);
                        let text = if let Some(classifiers) = cfg.group_classifiers.get(&id) {
                            nextjson::to_string_pretty(&config::RuleSet {
                                rules: rules.to_vec(),
                                classifiers: classifiers.clone(),
                            })
                        } else {
                            nextjson::to_string_pretty(&rules)
                        }
                        .map_err(anyhow::Error::msg)?;
                        println!("{text}");
                    }
                }
                GroupCommand::ByName(args) => {
                    ensure!(args.len() == 1, "expected group show <id>");
                    groups::show(&cfg, &args[0])?;
                }
                GroupCommand::Member { id, member, mode } => {
                    let name = cfg.group_name(&id);
                    let resolved = cfg.resolved_groups();
                    let effective = resolved.members.get(&name).context("unknown route group")?;
                    ensure!(
                        resolved.display_members(&cfg, &name).contains(&member),
                        "unknown member {member} in group {name}"
                    );
                    cfg.groups
                        .entry(name.clone())
                        .or_insert_with(|| effective.clone());
                    let off = cfg.group_off.entry(name).or_default();
                    if mode == "off" {
                        off.insert(member);
                    } else {
                        off.remove(&member);
                    }
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Switch { id, mode } => {
                    let name = cfg.group_name(&id);
                    ensure!(
                        cfg.groups.contains_key(&name),
                        "only saved route groups can be switched on or off: {id}"
                    );
                    if mode == "off" {
                        cfg.disabled_groups.insert(name);
                    } else {
                        cfg.disabled_groups.remove(&name);
                    }
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Copy { from, name } => {
                    let (updated, id) = cfg.copied_group(&from, &name.join(" "))?;
                    config::save(&dir, &previous, &updated.to_json()?)?;
                    println!("{} (group/{id})", updated.group_labels[&id]);
                }
                GroupCommand::Pick { id, member } => {
                    let id = cfg.group_name(&id);
                    cfg.pick_member(&id, &member)?;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Rename { from, to } => {
                    let updated = cfg.renamed_group(&from, &to)?;
                    config::save(&dir, &previous, &updated.to_json()?)?;
                }
                GroupCommand::List => {
                    let groups = cfg.resolved_groups();
                    for name in groups.ordered_names(&cfg.group_display_order) {
                        let members = groups.display_members(&cfg, name);
                        let legacy = format!("group/{name}");
                        let id = groups.public_refs.get(&legacy).unwrap_or(&legacy);
                        let state = if cfg.disabled_groups.contains(name) {
                            "\tstate=off"
                        } else {
                            ""
                        };
                        let off = cfg
                            .group_off
                            .get(name)
                            .map(|off| {
                                format!(
                                    "\toff={}",
                                    members
                                        .iter()
                                        .filter(|m| off.contains(*m))
                                        .cloned()
                                        .collect::<Vec<_>>()
                                        .join(",")
                                )
                            })
                            .unwrap_or_default();
                        if let Some(pick) = cfg.group_picks.get(name) {
                            let selected = members
                                .iter()
                                .find(|m| *m == pick)
                                .or(members.first())
                                .map_or("", String::as_str);
                            println!(
                                "{id}\tmanual\t{selected}\t{}{off}{state}",
                                members.join(" ")
                            );
                            continue;
                        } else if let Some(weights) = cfg.group_weights.get(name) {
                            let weights = members
                                .iter()
                                .map(|m| format!("{m}={}", weights.get(m).unwrap_or(&1)))
                                .collect::<Vec<_>>();
                            println!("{id}\tweight\t{}{off}{state}", weights.join(" "));
                            continue;
                        }
                        let strategy = cfg.group_strategy(name);
                        println!("{id}\t{strategy}\t{}{off}{state}", members.join(" "));
                    }
                }
                GroupCommand::Order { ids } => {
                    let groups = cfg.resolved_groups();
                    let mut seen = std::collections::BTreeSet::new();
                    let mut order = Vec::new();
                    for id in ids {
                        let name = cfg.group_name(&id);
                        ensure!(groups.members.contains_key(&name), "unknown group {id}");
                        ensure!(seen.insert(name.clone()), "group {id} is listed twice");
                        order.push(name);
                    }
                    order.extend(
                        groups
                            .ordered_names(&cfg.group_display_order)
                            .into_iter()
                            .filter(|name| !seen.contains(*name))
                            .cloned(),
                    );
                    cfg.group_display_order = order;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Auto { mode } => {
                    cfg.no_auto_groups = mode == "off";
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Place { id, members } => {
                    let id = cfg.group_name(&id);
                    ensure!(
                        cfg.group_match.contains_key(&id),
                        "placement requires a pattern group"
                    );
                    cfg.group_placed.remove(&id);
                    let current = cfg.expand_patterns(&id, &cfg.groups[&id]);
                    let mut seen = std::collections::BTreeSet::new();
                    for member in &members {
                        ensure!(
                            current.contains(member) && seen.insert(member),
                            "unknown or repeated member {member}"
                        );
                    }
                    if !members.is_empty() {
                        cfg.group_placed.insert(id, members);
                    }
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Restore { id } => {
                    let id = cfg.group_name(&id);
                    ensure!(cfg.hidden_auto_groups.remove(&id), "group is not hidden");
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::DefaultPatience { seconds } => {
                    cfg.default_group_patience = seconds;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::ClassifyTimeout { seconds } => {
                    cfg.classify_timeout = seconds;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Set {
                    id,
                    members,
                    context,
                    compact,
                    note,
                    first_content,
                    patience,
                    listed,
                    rotate,
                    quota,
                    stays,
                    weighted,
                    manual,
                    pick,
                    weight,
                } => {
                    let id = cfg.group_name(&id);
                    if let Some(n) = compact {
                        let route = format!("group/{id}");
                        if n == 0 {
                            cfg.model_compact.remove(&route);
                        } else {
                            cfg.model_compact.insert(route, n);
                        }
                    }
                    if let Some(window) = context {
                        if window == config::GroupContext::Largest {
                            cfg.group_context.remove(&id);
                        } else {
                            cfg.group_context.insert(id.clone(), window);
                        }
                    }
                    if members.is_empty() {
                        ensure!(cfg.groups.contains_key(&id), "unknown route group {id}");
                        ensure!(
                            note.is_none()
                                && first_content.is_none()
                                && patience.is_none()
                                && listed.is_none()
                                && !rotate
                                && quota.is_none()
                                && stays.is_none()
                                && !weighted
                                && !manual
                                && pick.is_none()
                                && weight.is_empty(),
                            "include group members when changing other group settings"
                        );
                        config::save(&dir, &previous, &cfg.to_json()?)?;
                        return Ok(());
                    }
                    let (rules, named): (Vec<_>, Vec<_>) = members
                        .into_iter()
                        .partition(|m| config::MemberPattern::is_pattern(m));
                    cfg.set_member_patterns(&id, rules)?;
                    cfg.reorder_named_members(&id, &named);
                    let members = cfg.expand_patterns(&id, &named);
                    let previous_pick = cfg
                        .group_picks
                        .remove(&id)
                        .or_else(|| cfg.group_last_picks.remove(&id))
                        .filter(|m| members.contains(m));
                    if let Some(pick) = pick {
                        ensure!(
                            members.contains(&pick),
                            "manual selection must name a member of {id}"
                        );
                        cfg.group_picks.insert(id.clone(), pick);
                    } else if manual {
                        cfg.group_picks.insert(
                            id.clone(),
                            previous_pick
                                .or_else(|| members.first().cloned())
                                .unwrap_or_default(),
                        );
                    } else if let Some(pick) = previous_pick {
                        cfg.group_last_picks.insert(id.clone(), pick);
                    }
                    let mut previous_weights = cfg
                        .group_weights
                        .remove(&id)
                        .or_else(|| cfg.group_last_weights.remove(&id))
                        .unwrap_or_default();
                    previous_weights.retain(|member, _| members.contains(member));
                    if !weight.is_empty() {
                        let count = weight.len();
                        let weights = weight
                            .into_iter()
                            .collect::<std::collections::BTreeMap<_, _>>();
                        ensure!(weights.len() == count, "duplicate member weight");
                        cfg.group_weights.insert(id.clone(), weights);
                    } else if weighted {
                        cfg.group_weights.insert(id.clone(), previous_weights);
                    } else if !previous_weights.is_empty() {
                        cfg.group_last_weights.insert(id.clone(), previous_weights);
                    }
                    cfg.group_quota.remove(&id);
                    if let Some(mode) = stays {
                        cfg.group_affinity.insert(id.clone(), mode);
                    }
                    if let Some(mode) = quota {
                        cfg.group_quota.insert(id.clone(), mode);
                    }
                    if rotate {
                        cfg.rotating_groups.insert(id.clone());
                    } else {
                        cfg.rotating_groups.remove(&id);
                    }
                    cfg.hidden_auto_groups.remove(&id);
                    match listed.as_deref() {
                        Some("no") => {
                            cfg.group_unlists.insert(id.clone());
                        }
                        Some("yes") => {
                            cfg.group_unlists.remove(&id);
                        }
                        _ => (),
                    }
                    if let Some(note) = note {
                        cfg.group_notes.insert(id.clone(), note);
                    }
                    if let Some(seconds) = first_content {
                        cfg.set_group_first_content(&id, seconds);
                    }
                    if let Some(seconds) = patience {
                        cfg.set_group_patience(&id, seconds);
                    }
                    cfg.groups.insert(id, named);
                    cfg.former_groups
                        .retain(|old, _| !cfg.groups.contains_key(old));
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
                GroupCommand::Remove { id } => {
                    let id = cfg.group_name(&id);
                    cfg.remove_group(&id)?;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
            }
        }
        Command::Agent {
            client,
            model,
            saved,
            profile,
            web_run,
            args,
        } => client.launch(
            &dir,
            model.as_deref(),
            saved,
            profile.as_deref(),
            web_run,
            args,
        )?,
        Command::ClientSetup {
            client,
            file,
            model,
            effort,
            web_run,
        } => {
            use crabforge_core::client_setup::{Client, Options, install_with_options};
            let path = install_with_options(
                &dir,
                Client::parse(&client)?,
                Options {
                    model: model.as_deref(),
                    effort: effort.as_deref(),
                    file: file.as_deref(),
                    web_run,
                },
            )?;
            println!("{}", path.display());
        }
        Command::LocalAgent {
            model,
            prompt,
            workspace,
            skills,
            web_model,
        } => {
            offline_agent::run(
                &dir,
                &model,
                prompt,
                workspace.as_deref(),
                &skills,
                web_model.as_deref(),
            )
            .await?;
        }
        Command::Models { provider, sync } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let p = cfg
                .providers
                .iter_mut()
                .find(|p| p.id == provider)
                .context("provider not found")?;
            let models = if (p.subscription().is_some() || p.subscription_plugin.is_some()) && sync
            {
                crabforge_core::catalog::refresh_provider(&dir, &p.id)
                    .await?
                    .models
            } else if let Some(site) = p.web_site {
                vec![site.model().to_owned()]
            } else {
                if crabforge_core::catalog::fixed_models(&p.endpoints).is_some() {
                    eprintln!(
                        "Using built-in model IDs. Availability depends on the upstream account."
                    );
                }
                if sync {
                    let catalog = crabforge_core::catalog::discover_with_key(
                        &dir,
                        &p.endpoints,
                        &p.key_env,
                        p.remote_gateway,
                        None,
                    )
                    .await?;
                    let models = catalog.sync_selection(p)?;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                    models
                } else {
                    crabforge_core::catalog::discover_provider(&dir, p).await?
                }
            };
            for model in models {
                println!("{model}");
            }
        }
        Command::Model {
            command:
                ModelCommand::Import {
                    provider,
                    model,
                    file,
                },
        } => {
            crabforge_core::offline::import(&dir, &provider, &model, &file)?;
            println!("{provider}/{model}");
        }
        Command::Model {
            command:
                ModelCommand::ImportHf {
                    provider,
                    model,
                    directory,
                    output,
                    converter,
                    python,
                },
        } => {
            crabforge_core::offline::convert_hugging_face(&directory, &output, &python, &converter)
                .await?;
            crabforge_core::offline::import(&dir, &provider, &model, &output).with_context(
                || {
                    format!(
                        "GGUF saved to {}; register it with model import",
                        output.display()
                    )
                },
            )?;
            println!("{provider}/{model}");
        }
        Command::Model {
            command: ModelCommand::FastOffered { model, value },
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let id = cfg.renamed_model(&model).unwrap_or(model);
            let (pid, m) = id.split_once('/').context("expected provider/model")?;
            let p = cfg
                .providers
                .iter_mut()
                .find(|p| p.id == pid)
                .context("unknown provider")?;
            ensure!(
                p.models.iter().any(|name| name == m) || p.fast_offered.contains(m),
                "unknown model {id}"
            );
            if let Some(value) = &value {
                p.set_fast_offered(m, value == "on")?;
            }
            let state = if p.fast_offered.contains(m) {
                "on"
            } else {
                "off"
            };
            if value.is_some() {
                config::save(&dir, &previous, &cfg.to_json()?)?;
            }
            println!("{id}: {state}");
        }
        Command::Model {
            command:
                ModelCommand::Tier {
                    model,
                    tier,
                    agent,
                    reset,
                },
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let id = cfg.renamed_model(&model).unwrap_or(model);
            let agent = agent.map(|s| s.trim().to_ascii_lowercase());
            let agent = agent.as_deref();
            if tier.is_some() || reset {
                cfg.set_model_tier(
                    &id,
                    agent,
                    config::ModelTier::parse(tier.as_deref().unwrap_or_default())?,
                )?;
                config::save(&dir, &previous, &cfg.to_json()?)?;
            } else {
                let (pid, m) = id.split_once('/').context("expected provider/model")?;
                ensure!(
                    cfg.model_tier(&id, agent).is_some()
                        || cfg
                            .providers
                            .iter()
                            .any(|p| p.id == pid && p.models.iter().any(|name| name == m)),
                    "unknown model {id}"
                );
            }
            let speed = match cfg.model_tier(&id, agent) {
                Some(config::ModelTier::Priority) => "fast",
                Some(config::ModelTier::Ultrafast) => "ultrafast",
                None if agent.is_some() => "inherit",
                None => "usual",
            };
            println!("{id}: {speed}");
        }
        Command::Model {
            command: ModelCommand::Api { values, reset },
        } => {
            let (models, requested) = match values.split_last() {
                Some((last, models)) if !last.contains('/') && !models.is_empty() => {
                    ensure!(!reset, "--reset cannot be combined with an API name");
                    (models, Some(last.as_str()))
                }
                _ => (values.as_slice(), reset.then_some("auto")),
            };
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let choice = requested
                .filter(|api| *api != "auto")
                .map(config::ModelApi::parse)
                .transpose()?;
            for id in models {
                let (provider, model) = id.split_once('/').context("expected provider/model")?;
                let p = cfg
                    .providers
                    .iter_mut()
                    .find(|p| p.id == provider)
                    .context("unknown provider")?;
                if requested.is_some() {
                    p.set_model_api(model, choice)?;
                } else {
                    ensure!(p.models.iter().any(|m| m == model), "unknown model {id}");
                }
            }
            if requested.is_some() {
                config::save(&dir, &previous, &cfg.to_json()?)?;
            }
            print_model_apis(&cfg, models)?;
        }
        Command::Model {
            command: ModelCommand::Apis { provider },
        } => {
            let cfg = config::load(&dir)?;
            if let Some(provider) = provider {
                let p = cfg
                    .providers
                    .iter()
                    .find(|p| p.id == provider)
                    .context("unknown provider")?;
                let ids = p
                    .models
                    .iter()
                    .map(|m| format!("{provider}/{m}"))
                    .collect::<Vec<_>>();
                print_model_apis(&cfg, &ids)?;
            } else {
                let saved: BTreeMap<_, _> = cfg
                    .providers
                    .iter()
                    .flat_map(|p| {
                        p.model_apis
                            .iter()
                            .map(move |(m, api)| (format!("{}/{m}", p.id), api))
                    })
                    .collect();
                println!(
                    "{}",
                    nextjson::to_string_pretty(&saved).map_err(anyhow::Error::msg)?
                );
            }
        }
        Command::Model {
            command: ModelCommand::Id { model, id, reset },
        } => {
            let previous = config::snapshot(&dir)?;
            let cfg = config::Config::parse(&previous)?;
            let canonical = cfg.renamed_model(&model).unwrap_or(model);
            let (provider, local) = canonical
                .split_once('/')
                .context("expected provider/model")?;
            let p = cfg
                .providers
                .iter()
                .find(|p| p.id == provider)
                .context("unknown provider")?;
            let local = p.former_models.get(local).map_or(local, String::as_str);
            ensure!(
                p.models.iter().any(|m| m == local) || p.model_ids.contains_key(local),
                "unknown model"
            );
            let own = p.original_id(local);
            let listed = if id.is_some() || reset {
                let next = cfg.renamed_model_id(&canonical, id.as_deref())?;
                config::save(&dir, &previous, &next.to_json()?)?;
                id.as_deref().map(str::trim).unwrap_or(own)
            } else {
                local
            };
            println!("{provider}/{listed} ({own})");
        }
        Command::Model {
            command: ModelCommand::Ids,
        } => {
            let ids: BTreeMap<_, _> = config::load(&dir)?
                .providers
                .into_iter()
                .flat_map(|p| {
                    p.model_ids
                        .into_iter()
                        .map(move |(id, name)| (format!("{}/{id}", p.id), name))
                })
                .collect();
            println!(
                "{}",
                nextjson::to_string_pretty(&ids).map_err(anyhow::Error::msg)?
            );
        }
        Command::Model {
            command: ModelCommand::Wire { model, name, reset },
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            let (provider, id) = model
                .split_once('/')
                .context("expected provider/model or provider/*")?;
            let p = cfg
                .providers
                .iter_mut()
                .find(|p| p.id == provider)
                .context("unknown provider")?;
            ensure!(
                p.supports_wire_names(),
                "provider does not support upstream names"
            );
            ensure!(
                id == "*" || p.models.iter().any(|m| m == id),
                "unknown model {model}"
            );
            let changed = if let Some(name) = name {
                p.upstream_names.insert(id.to_owned(), name);
                true
            } else if reset {
                let removed = p.upstream_names.remove(id).is_some();
                if !removed {
                    eprintln!("No upstream name was set for {model}");
                }
                removed
            } else {
                false
            };
            if changed {
                cfg.validate()?;
                config::save(&dir, &previous, &cfg.to_json()?)?;
            }
            let p = cfg.providers.iter().find(|p| p.id == provider).unwrap();
            let source = if p.upstream_names.contains_key(id) {
                model.as_str()
            } else if p.upstream_names.contains_key("*") {
                &format!("{provider}/*")
            } else {
                "catalog"
            };
            println!("{} ({source})", p.wire_name(id));
            if id == "*" {
                for key in p.upstream_names.keys().filter(|k| *k != "*") {
                    println!("{provider}/{key} -> {}", p.wire_name(key));
                }
            }
        }
        Command::Model {
            command: ModelCommand::Wires,
        } => {
            let names: BTreeMap<_, _> = config::load(&dir)?
                .providers
                .into_iter()
                .flat_map(|p| {
                    p.upstream_names
                        .into_iter()
                        .map(move |(id, name)| (format!("{}/{id}", p.id), name))
                })
                .collect();
            println!(
                "{}",
                nextjson::to_string_pretty(&names).map_err(anyhow::Error::msg)?
            );
        }
        Command::Model {
            command:
                ModelCommand::Alias {
                    model,
                    target,
                    reset,
                },
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            if reset || target.is_some() {
                cfg.set_usage_alias(&model, target.as_deref())?;
                config::save(&dir, &previous, &cfg.to_json()?)?;
            }
            println!("{}", cfg.usage_label(&model)?);
        }
        Command::Model {
            command: ModelCommand::Aliases,
        } => {
            println!(
                "{}",
                nextjson::to_string_pretty(&config::load(&dir)?.usage_aliases)
                    .map_err(anyhow::Error::msg)?
            );
        }
        Command::Model {
            command: ModelCommand::Context(limit),
        } => prices::limit(&dir, limit, false)?,
        Command::Model {
            command: ModelCommand::Output(limit),
        } => prices::limit(&dir, limit, true)?,
        Command::Model {
            command: ModelCommand::Window { agent, values },
        } => prices::windows(&dir, agent, values)?,
        Command::Model {
            command: ModelCommand::CompactAt(limit),
        } => prices::compact_at(&dir, limit)?,
        Command::Model {
            command: ModelCommand::Compact { target, policy },
        } => prices::compact(&dir, target, policy)?,
        Command::Model {
            command: ModelCommand::CompactPct { agent, percent },
        } => prices::compact_pct(&dir, agent, percent)?,
        Command::Model {
            command: ModelCommand::Prices,
        } => {
            prices::list(&config::load(&dir)?)?;
        }
        Command::Model {
            command:
                ModelCommand::Price {
                    id,
                    rates,
                    input,
                    output,
                    cache_read,
                    cache_write,
                    cache_write_1h,
                    tier,
                    clear,
                },
        } => {
            let price = if let Some(raw) = rates {
                Some(prices::parse(&raw)?)
            } else {
                input
                    .zip(output)
                    .map(|(input, output)| crabforge_core::usage::Prices {
                        input,
                        output,
                        cache_read,
                        cache_write,
                        cache_write_1h,
                    })
            };
            prices::model(&dir, &id, price, &tier, clear)?;
        }
        Command::Model {
            command: ModelCommand::Spec { id, reasoning },
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            if let Some(reasoning) = reasoning {
                let levels = if reasoning.trim().eq_ignore_ascii_case("auto") {
                    vec![]
                } else {
                    reasoning
                        .split(',')
                        .map(|level| level.trim().to_ascii_lowercase())
                        .collect()
                };
                cfg.set_model_efforts(&id, levels)?;
                config::save(&dir, &previous, &cfg.to_json()?)?;
            }
            println!(
                "{}",
                cfg.model_efforts
                    .get(&id)
                    .map_or_else(|| "auto".into(), |levels| levels.join(","))
            );
        }
        Command::Profile { command } => {
            use crabforge_core::client_setup::profiles;
            let snapshot = || profiles::snapshot(&dir);
            match command {
                ProfileCommand::List => println!("{}", snapshot()?),
                ProfileCommand::Sync(sync) => {
                    sync.execute(&dir, crabforge_core::backup_sync::Section::Profiles)?
                }
                ProfileCommand::Save { name, clients } => {
                    let mut profile = profiles::Profile::new();
                    for entry in clients {
                        let (id, model) = entry
                            .split_once('=')
                            .context("expected client=provider/model")?;
                        profile.entry(id.into()).or_default().push(model.into());
                    }
                    profiles::save(&dir, &snapshot()?, &name, Some(profile))?;
                }
                ProfileCommand::Use { name } => {
                    for file in profiles::apply(&dir, &snapshot()?, &name)? {
                        println!("{}", file.display());
                    }
                }
                ProfileCommand::Remove { name } => {
                    profiles::save(&dir, &snapshot()?, &name, None)?;
                }
            }
        }
        Command::Agents {
            command: Some(AgentsCommand::AgySubagent { model, clear }),
        } => {
            let previous = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&previous)?;
            if let Some(id) = model.or_else(|| clear.then(String::new)) {
                ensure!(
                    clear || crabforge_core::client_setup::available_models(&cfg)?.contains(&id),
                    "choose a listed model or group for agy subagents"
                );
                if cfg.agy_subagent != id {
                    cfg.agy_subagent = id;
                    config::save(&dir, &previous, &cfg.to_json()?)?;
                }
            }
            println!("{}", nextjson::json!({"agy.subagent":cfg.agy_subagent}));
        }
        Command::Agents {
            command: Some(AgentsCommand::Sync(sync)),
        } => sync.execute(&dir, crabforge_core::backup_sync::Section::Agents)?,
        Command::Agents {
            command: Some(AgentsCommand::SyncSettings(sync)),
        } => sync.execute(&dir, crabforge_core::backup_sync::Section::AgentFiles)?,
        Command::Agents {
            command: Some(AgentsCommand::UndoSettings { agent }),
        } => crabforge_core::client_setup::preferences::undo(&dir, &agent)?,
        Command::Agents { command: None } => {
            let base = config::load(&dir)?.listen;
            for (id, name) in crabforge_core::agents::CLIENTS {
                println!("{name}\thttp://{base}/agent/{id}");
            }
        }
        Command::OmpProfiles => agent::Agent::omp_profiles(&dir)?,
        Command::OmpRoles {
            profile,
            role,
            model,
            ..
        } => {
            use crabforge_core::agents::{omp_profiles, omp_settings::roles};
            let cfg = config::load(&dir)?;
            let home = omp_profiles::settings_directory(&dir, profile.as_deref())?;
            if let Some(name) = role {
                roles::save_role(&home, &cfg, &name, model.as_deref(), None)?;
            }
            println!(
                "{}",
                nextjson::to_string_pretty(&roles::read_roles(&home, &cfg)?)
                    .map_err(anyhow::Error::msg)?
            );
        }
        Command::OmpSync { profile } => println!(
            "{}",
            crabforge_core::agents::omp_catalog::sync(&dir, profile.as_deref())?
        ),
        Command::OmpProtocol { profile, protocol } => {
            use crabforge_core::agents::omp_catalog;
            if let Some(choice) = protocol {
                omp_catalog::set_protocol(&dir, profile.as_deref(), &choice, None)?;
            }
            println!("{}", omp_catalog::read_protocol(&dir, profile.as_deref())?);
        }
        Command::OmpThinking {
            profile,
            session,
            role,
            level,
        } => {
            use crabforge_core::agents::{omp_profiles, omp_settings};
            let home = omp_profiles::settings_directory(&dir, profile.as_deref())?;
            let changes = omp_settings::ThinkingChanges {
                session,
                roles: role.zip(level).into_iter().collect(),
            };
            println!(
                "{}",
                nextjson::to_string_pretty(&omp_settings::save_thinking(&home, None, &changes)?)
                    .map_err(anyhow::Error::msg)?
            );
        }
        Command::OmpAdvisor {
            profile,
            review,
            wait,
            wake,
        } => {
            use crabforge_core::agents::{omp_profiles, omp_settings};
            let home = omp_profiles::settings_directory(&dir, profile.as_deref())?;
            let changes = omp_settings::AdvisorChanges { review, wait, wake };
            println!(
                "{}",
                nextjson::to_string_pretty(&omp_settings::save_advisor(&home, None, &changes)?)
                    .map_err(anyhow::Error::msg)?
            );
        }
        Command::Catalog => println!("{}", crabforge_core::catalog::presets()?),
        Command::ProjectInstructions { project, edit } => edit.run(&dir, Some(&project))?,
        Command::UserInstructions(edit) => edit.run(&dir, None)?,
        Command::InstructionSets { command } => command.run(&dir)?,
        Command::ImportBackupInstructions {
            file,
            agent,
            set,
            revision,
            apply,
        } => {
            use crabforge_core::project_instructions::{BackupInstructions, import_backup};
            let passphrase = backup_passphrase()?;
            let report = import_backup(
                &dir,
                &file,
                &passphrase,
                BackupInstructions {
                    agent: &agent,
                    set: set.as_deref(),
                    revision: revision.as_deref(),
                    apply,
                },
            )?;
            println!(
                "{}",
                nextjson::to_string_pretty(&report).map_err(anyhow::Error::msg)?
            );
        }
        Command::Memory { command } => memory::run(&dir, command).await?,
        Command::Rules { command } => rules::run(&dir, command)?,
        Command::Skills { command } => skills::run(&dir, command)?,
        Command::Environment { command } => environment::run(&dir, command)?,
        Command::Hooks { project, command } => hooks::run(&dir, project.as_deref(), command)?,
        Command::ClaudePlugins { project, command } => {
            claude_plugins::run(&dir, project.as_deref(), command)?
        }
        Command::PluginBundles { command } => plugin_bundles::run(&dir, command)?,
        Command::SubscriptionPlugin { command } => subscription_plugins::run(&dir, command).await?,
        Command::Subagents { project, command } => agent_files::run(
            &dir,
            crabforge_core::agent_files::Kind::Subagent,
            project.as_deref(),
            command,
        )?,
        Command::Commands { command } => agent_files::run(
            &dir,
            crabforge_core::agent_files::Kind::Command,
            None,
            command,
        )?,
        Command::ProjectMcp { command } => Box::pin(project_mcp::run(&dir, command)).await?,
        Command::Sessions { agent, limit } => println!(
            "{}",
            nextjson::to_string_pretty(&crabforge_core::sessions::list(
                &dir,
                agent.map(Into::into),
                usize::from(limit),
            )?)
            .map_err(anyhow::Error::msg)?
        ),
        Command::Mcp { command } => memory::serve(&dir, command)?,
        Command::FastTools { command } => {
            use crabforge_core::fast_tools;
            match command {
                FastTools::Mcp => fast_tools::serve().await?,
                FastTools::SessionStart => fast_tools::session_start().await,
                action => {
                    let enabled = match action {
                        FastTools::On => Some(true),
                        FastTools::Off => Some(false),
                        _ => None,
                    };
                    println!("{}", fast_tools::configure(&dir, enabled)?);
                }
            }
        }
        Command::Config { file: None } => println!("{}", config::snapshot(&dir)?),
        Command::McpRouter {
            state,
            tools,
            sessions,
            vision,
            image_gen,
            video_gen,
            web_search,
            search_all,
            searcher_then,
            search_api_plan,
            search_first,
            search_count,
            search_apis,
        } => {
            let before = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&before)?;
            if let Some(tools) = &tools {
                cfg.mcp_all_tools = tools == "all";
            }
            if state != "status" {
                cfg.mcp_router = state == "on";
            }
            let change_sessions = !sessions.is_empty();
            if change_sessions {
                ensure!(
                    sessions.len() == 1 || !sessions.iter().any(|s| s == "none"),
                    "use --sessions none on its own"
                );
                cfg.mcp_session_agents = sessions.into_iter().filter(|s| s != "none").collect();
            }
            if let Some(id) = &vision {
                cfg.vision = id.trim().to_owned();
            }
            if let Some(id) = &image_gen {
                cfg.image_gen = id.trim().to_owned();
            }
            if let Some(id) = &video_gen {
                cfg.video_gen = id.trim().to_owned();
            }
            if let Some(id) = &web_search {
                cfg.web_search = id.trim().to_owned();
            }
            if let Some(mode) = &search_all {
                cfg.search_all = mode == "on";
            }
            let change_alternatives = !searcher_then.is_empty();
            if change_alternatives {
                ensure!(
                    searcher_then.len() == 1 || !searcher_then.iter().any(|s| s == "none"),
                    "use --search-then none on its own"
                );
                cfg.searcher_then = searcher_then.into_iter().filter(|s| s != "none").collect();
            }
            if let Some(plan) = &search_api_plan {
                let plan = plan.trim();
                ensure!(
                    !plan.is_empty(),
                    "use --search-api-plan none to clear the plan"
                );
                cfg.search_api_plan = if plan == "none" {
                    String::new()
                } else {
                    plan.to_owned()
                };
            }
            if let Some(first) = &search_first {
                cfg.search_first = if first == "api" {
                    config::SearchFirst::Api
                } else {
                    config::SearchFirst::Provider
                };
            }
            if let Some(n) = search_count {
                cfg.search_count = Some(n);
            }
            for setting in &search_apis {
                cfg.set_search_api(setting)?;
            }
            if state != "status"
                || tools.is_some()
                || change_sessions
                || vision.is_some()
                || image_gen.is_some()
                || video_gen.is_some()
                || web_search.is_some()
                || search_all.is_some()
                || change_alternatives
                || search_api_plan.is_some()
                || search_first.is_some()
                || search_count.is_some()
                || !search_apis.is_empty()
            {
                config::save(&dir, &before, &cfg.to_json()?)?;
            }
            if state != "status" {
                crabforge_core::project_mcp::library::sync_router(&dir)
                    .context("MCP router setting saved, project sync incomplete")?;
            }
            println!(
                "{}",
                nextjson::json!({"mcp_router":cfg.mcp_router,"mcp_all_tools":cfg.mcp_all_tools,"mcp_session_agents":cfg.mcp_session_agents,
                    "vision":if cfg.vision.is_empty() { "auto" } else { &cfg.vision },
                    "image_gen":if cfg.image_gen.is_empty() { "auto" } else { &cfg.image_gen },
                    "video_gen":if cfg.video_gen.is_empty() { "auto" } else { &cfg.video_gen },
                    "web_search":if cfg.web_search.is_empty() { "auto" } else { &cfg.web_search },
                    "search_all":cfg.search_all,"searcher_then":cfg.searcher_then,
                    "search_api_plan":cfg.search_api_plan,"search_first":cfg.search_first,
                    "search_count":cfg.search_count.unwrap_or(6),"search_apis":cfg.search_apis})
            );
        }
        Command::Sharing { state, allowed } => {
            let before = config::snapshot(&dir)?;
            let mut cfg = config::Config::parse(&before)?;
            if state == "status" {
                ensure!(allowed.is_empty(), "--allow requires on or off");
            } else {
                cfg.share_lan = state == "on";
                if !allowed.is_empty() {
                    cfg.allowed_ips = if allowed == ["all"] {
                        Default::default()
                    } else {
                        allowed.into_iter().collect()
                    };
                }
                config::save(&dir, &before, &cfg.to_json()?)?;
            }
            println!(
                "{}",
                nextjson::json!({"share_lan":cfg.share_lan,"allowed_ips":cfg.allowed_ips,"listen":cfg.listen.to_string()})
            );
        }
        Command::Config { file: Some(path) } => {
            use std::io::Read;
            let previous = config::snapshot(&dir)?;
            let mut text = String::new();
            std::fs::File::open(path)?
                .take(config::MAX_CONFIG as u64 + 1)
                .read_to_string(&mut text)?;
            ensure!(
                text.len() <= config::MAX_CONFIG,
                "configuration exceeds 1 MiB"
            );
            config::save_and_sync_projects(&dir, &previous, &text)?;
        }
        Command::Key => println!("{}", config::token(&dir)?),
        Command::GatewayKey { command } => gateway_keys::run(&dir, command)?,
        Command::PeerId => println!("{}", peer::identity(&dir)?.public().to_peer_id()),
        Command::PeerInvite {
            client,
            addresses,
            ttl,
        } => {
            println!("{}", peer::invite::issue(&dir, &client, addresses, ttl)?);
        }
        Command::PeerCheck { gateway, invite } => {
            let invite = read_invitation(invite)?;
            let verified = Box::pin(peer::invite::connect(
                peer::identity(&dir)?,
                &gateway,
                &invite,
            ))
            .await?;
            println!("{}", verified.report());
        }
        Command::Serve => {
            let mut service = Box::pin(Service::start(&dir)).await?;
            eprintln!("HTTP http://{}/v1", service.addr);
            if let Some(peer) = &service.peer {
                eprintln!("P2P {}", peer.address);
            }
            tokio::select! { r=service.wait()=>r?, r=tokio::signal::ctrl_c()=>{r?;service.stop().await;} }
        }
        Command::Tunnel {
            remote,
            invite,
            relay_fallback,
            listen,
        } => {
            ensure!(listen.ip().is_loopback(), "tunnel must bind to loopback");
            let key = peer::identity(&dir)?;
            let (addr, mut task) = if let Some(invite) = invite {
                let invite = read_invitation(invite)?;
                let verified = Box::pin(peer::invite::connect(key, &remote, &invite)).await?;
                eprintln!("{}", verified.report());
                Box::pin(verified.tunnel(listen)).await?
            } else {
                Box::pin(peer::tunnel_with_relay(
                    key,
                    &remote,
                    relay_fallback.as_deref(),
                    listen,
                ))
                .await?
            };
            eprintln!("Tunnel http://{addr}/v1");
            tokio::select! { r=&mut task=>r.context("tunnel task")??, r=tokio::signal::ctrl_c()=>{r?;task.abort();} }
        }
        Command::Web {
            site,
            register: true,
            ..
        } => {
            let site = Site::from_name(&site)?;
            crabforge_core::webchat::register_provider(&dir, site)?;
            println!("{0}/{0}", site.model());
        }
        Command::Web {
            site, login: false, ..
        } => config::open_web(&site)?,
        Command::Web {
            site, login: true, ..
        } => {
            let site = Site::from_name(&site)?;
            let browsers = Browsers::default();
            let mut login = browsers.open_login(&dir, site).await?;
            let result = async {
                eprintln!("Complete sign-in in the browser, then press Enter here.");
                let mut line = String::new();
                ensure!(
                    std::io::stdin().read_line(&mut line)? > 0,
                    "sign-in was cancelled"
                );
                if let Some(warning) = login.verify(&dir).await? {
                    eprintln!("{warning}");
                }
                Ok::<_, anyhow::Error>(())
            }
            .await;
            login.close().await;
            result?;
        }
    }
    Ok(())
}
