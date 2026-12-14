pub(crate) const AGY: &str = "Antigravity CLI";

/// IDs used in the agent-specific gateway address, matching the reference clients.
pub const CLIENTS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("opencode", "OpenCode"),
    ("mimocode", "MiMo Code"),
    ("deveco", "DevEco Code"),
    ("pi", "Pi"),
    ("goose", "Goose"),
    ("cursor", "Cursor CLI"),
    ("copilot", "Copilot CLI"),
    ("vscode", "VS Code"),
    ("crush", "Crush"),
    ("dsh", "DeepSeek Harness"),
    ("commandcode", "Command Code"),
    ("fx", "fx"),
    ("omp", "omp"),
    ("omo", "OmO"),
    ("devin", "Devin"),
    ("hermes", "Hermes Agent"),
    ("morph", "Mister Morph"),
    ("kimi", "Kimi Code"),
    ("muse", "Muse Code"),
    ("empryo", "Empryo"),
    ("nanobot", "nanobot"),
    ("miniq", "miniQ"),
    ("paimon", "Paimon"),
    ("minimax-code", "MiniMax Code"),
    ("craft-agents", "Craft Agents"),
    ("tuanjie-cowork", "Tuanjie Cowork"),
    ("droid", "Droid"),
    ("grok", "Grok Build"),
    ("kigi", "Kigi"),
    ("zcode", "ZCode"),
    ("hanako", "OpenHanako"),
    ("atomcode", "AtomCode"),
    ("ocr", "Open Code Review"),
    ("snow", "Snow CLI"),
    ("qwenpaw", "QwenPaw"),
    ("alma", "Alma"),
    ("shelley", "Shelley"),
    ("claude-desktop", "Claude Desktop"),
    ("claude-science", "Claude Science"),
    ("agy", AGY),
    ("gemini", "Gemini CLI"),
    ("dim", "Dim"),
    ("antigravity", "Antigravity"),
    ("openchamber", "OpenChamber"),
    ("stepcode", "StepCode"),
    ("mothx", "MothX"),
    ("penguin", "PenguinHarness"),
    ("aside", "Aside"),
    ("prime-agent", "Prime Agent"),
    ("mu", "mu"),
    ("cursor-local", "Cursor Private Inference"),
    ("zed", "Zed"),
    ("vscode-insiders", "VS Code Insiders"),
    ("vscodium", "VSCodium"),
    ("zoo-code", "Zoo Code"),
    ("copilot-jetbrains", "Copilot (JetBrains)"),
    ("air", "JetBrains Air"),
    ("air-ide", "Air (JetBrains IDEs)"),
    ("ds-bot", "DS Bot"),
    ("reasonix", "Reasonix Studio"),
    ("qwen", "Qwen Code"),
    ("ante", "Ante"),
    ("astrbot", "AstrBot"),
    ("openclaw", "OpenClaw"),
    ("jcode", "jcode"),
    ("vibe", "Mistral Vibe"),
    ("cline", "Cline"),
    ("qoder", "Qoder"),
    ("qoder-cn", "Qoder CN"),
    ("grok-app", "Grok App"),
    ("workbuddy", "WorkBuddy"),
    ("workbuddy-ai", "WorkBuddy AI"),
    ("codebuddy", "CodeBuddy"),
    ("pencil", "Pencil"),
    ("paseo", "Paseo"),
    ("openpencil", "OpenPencil"),
    ("openbot", "OpenBot"),
    ("obsidian", "Obsidian"),
    ("newmax", "NewMax"),
    ("liveagent", "LiveAgent"),
    ("raycast", "Raycast"),
    ("kirocrew", "Kiro Crew"),
    ("t3code", "T3 Code"),
    ("openmausbot", "OpenMausBot"),
    ("avibe", "Avibe"),
    ("kun", "Kun"),
    ("nowledge-mem", "Nowledge Mem"),
    ("cindy", "Cindy"),
    ("aionui", "AionUi"),
    ("cherrystudio", "Cherry Studio"),
    ("lody", "Lody"),
];

pub fn by_path(path: &str) -> (&str, Option<&'static str>) {
    let (path, client) = client_by_path(path);
    (path, client.map(|(_, name)| name))
}

pub(crate) type ClientInfo = (&'static str, &'static str);

pub(crate) fn client_by_path(path: &str) -> (&str, Option<ClientInfo>) {
    if let Some((id, rest)) = path.strip_prefix("agent/").and_then(|s| s.split_once('/'))
        && let Some(&client) = CLIENTS.iter().find(|(known, _)| *known == id)
    {
        return (rest, Some(client));
    }
    (path, None)
}

mod command;
mod pi;
mod probe;
pub use pi::check_pi_provider;
pub(crate) use probe::{client_probe, client_version, parse_version};
pub mod omp_catalog;
pub mod omp_profiles;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeAgent {
    Claude,
    Codex,
    Grok,
    Omp,
    Pi,
}

impl NativeAgent {
    pub fn by_id(id: &str) -> Option<Self> {
        match id {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "grok" => Some(Self::Grok),
            "omp" => Some(Self::Omp),
            "pi" => Some(Self::Pi),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Grok => "grok",
            Self::Omp => "omp",
            Self::Pi => "pi",
        }
    }

    pub(crate) fn home(self) -> Option<std::path::PathBuf> {
        use std::{env, path::PathBuf};

        let (key, folder) = match self {
            Self::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
            Self::Codex => ("CODEX_HOME", ".codex"),
            Self::Grok => ("GROK_HOME", ".grok"),
            Self::Omp => {
                let name = env::var_os("PI_CONFIG_DIR")
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| ".omp".into());
                return Some(env::home_dir()?.join(name).join("agent"));
            }
            Self::Pi => ("PI_CODING_AGENT_DIR", ".pi/agent"),
        };
        env::var_os(key)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::home_dir().map(|home| home.join(folder)))
    }
}
pub mod omp_settings;
mod user_agent;
pub(crate) mod yaml;
pub use command::{DesktopClient, gateway_command, installed_command};
pub(crate) use user_agent::client_name;

/// Model configuration shared by the Pi clients and Oh My Pi.
#[derive(nextjson::NsonSerialize)]
pub struct PiModel<'a> {
    id: &'a str,
    #[njson(rename = "contextWindow", skip_serializing_if = "Option::is_none")]
    context_window: Option<u32>,
    #[njson(rename = "maxTokens", skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    api: Option<&'a str>,
    #[njson(rename = "baseUrl", skip_serializing_if = "Option::is_none")]
    base_url: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    compat: Option<PiCompatibility>,
}

#[derive(nextjson::NsonSerialize)]
struct PiCompatibility {
    #[njson(rename = "supportsStrictMode")]
    supports_strict_mode: bool,
}

pub fn pi_model<'a>(
    id: &'a str,
    root: &str,
    api: &'a str,
    protocols: Option<&crate::gateway::NativeProtocols>,
    binary: &str,
) -> PiModel<'a> {
    let mut model = PiModel {
        id,
        context_window: protocols.and_then(|info| info.context_window()),
        max_tokens: protocols.and_then(|info| info.max_output_tokens()),
        api: None,
        base_url: None,
        compat: None,
    };
    let selected = if api == "openai-completions" {
        protocols.copied().unwrap_or_default().pi_api()
    } else {
        api
    };
    // Pi and mu's Google adapter cannot use the custom fetch supplied by SDK hosts.
    if selected == "google-generative-ai"
        && matches!(binary, "pi" | "mu")
        && api == "openai-completions"
    {
        return model;
    }
    if selected != api {
        model.api = Some(selected);
        model.base_url = match selected {
            "anthropic-messages" => Some(root.into()),
            "google-generative-ai" => Some(format!("{root}/v1beta")),
            _ => None,
        };
    }
    if selected == "openai-responses" && binary != "omp" {
        model.compat = Some(PiCompatibility {
            supports_strict_mode: true,
        });
    }
    model
}
