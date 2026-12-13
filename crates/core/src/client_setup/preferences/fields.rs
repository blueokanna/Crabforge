//! The same field and value checks apply on both sides of an agentFiles merge.
//! Only known preferences participate. In particular an unknown extension
//! cannot turn a preference into a command, a credential or a model override.
use crate::redaction::{contains_sensitive_bytes, credentials};
use nextjson::{Value, json};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Toggle,
    ReviewedToggle,
    Theme,
    Days,
    Directory,
    Directories,
    Rules,
    Choices(&'static [&'static str]),
    Access(&'static [&'static str]),
}

use Kind::*;

pub(super) fn fields(agent: &str) -> &'static [(&'static str, Kind)] {
    match agent {
        "claude" => &[
            ("theme", Theme),
            ("includeCoAuthoredBy", Toggle),
            ("cleanupPeriodDays", Days),
            ("notesDir", Directory),
            ("spinnerTipsEnabled", Toggle),
            ("showTurnDuration", Toggle),
            ("showThinkingSummaries", Toggle),
            ("respectGitignore", ReviewedToggle),
            ("terminalProgressBarEnabled", Toggle),
            (
                "preferredNotifChannel",
                Choices(&[
                    "auto",
                    "iterm2",
                    "iterm2_with_bell",
                    "terminal_bell",
                    "notifications_disabled",
                ]),
            ),
            (
                "permissions.defaultMode",
                Access(&["default", "acceptEdits", "plan", "dontAsk"]),
            ),
            ("permissions.allow", Rules),
            ("permissions.deny", Rules),
            ("permissions.ask", Rules),
            ("permissions.additionalDirectories", Directories),
        ],
        "codex" => &[
            (
                "approval_policy",
                Access(&["untrusted", "on-request", "on-failure"]),
            ),
            ("sandbox_mode", Access(&["read-only", "workspace-write"])),
            ("sandbox_workspace_write.writable_roots", Directories),
            ("features.web_search_request", ReviewedToggle),
            ("tui.theme", Theme),
            ("tui.animations", Toggle),
            ("tui.show_tooltips", Toggle),
            (
                "tui.alternate_screen",
                Choices(&["auto", "always", "never"]),
            ),
            ("verbosity", Choices(&["low", "medium", "high"])),
            ("personality", Choices(&["none", "friendly", "pragmatic"])),
        ],
        "pi" => &[
            ("theme", Theme),
            ("hideThinkingBlock", Toggle),
            ("quietStartup", Toggle),
            ("collapseChangelog", Toggle),
            ("showHardwareCursor", Toggle),
            ("clearOnShrink", Toggle),
            ("terminal.showImages", ReviewedToggle),
            ("terminal.clearOnShrink", Toggle),
            ("images.autoResize", Toggle),
            ("steeringMode", Choices(&["all", "one-at-a-time"])),
            ("followUpMode", Choices(&["all", "one-at-a-time"])),
        ],
        _ => &[],
    }
}

const HOME: &str = "\0home\0/";

fn safe(text: &str) -> bool {
    if text.len() > 1024 || text.trim().is_empty() {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    !text.chars().any(char::is_control)
        && !contains_sensitive_bytes(text.as_bytes())
        && !credentials::command(text)
        && ![
            "magpie",
            "crabforge",
            "localhost",
            "127.0.0.1",
            "[::1]",
            "://",
        ]
        .iter()
        .any(|word| lower.contains(word))
}

// The marker is only meaningful at the beginning of a directory value.
// Never expand a remote path into an absolute path outside the user's home.
fn directory(text: &str, home: &Path, remote: bool) -> Option<String> {
    let relative = if remote {
        text.strip_prefix(HOME)?.to_owned()
    } else {
        let path = Path::new(text).strip_prefix(home).ok()?.to_str()?;
        if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path.to_owned()
        }
    };
    (safe(&relative)
        && relative
            .split('/')
            .all(crate::skills::tree::windows_filename))
    .then(|| format!("{HOME}{relative}"))
}

impl Kind {
    pub(super) fn union(self, agent: &str) -> bool {
        agent == "claude" && matches!(self, Rules | Directories)
    }

    pub(super) fn automatic(self) -> bool {
        matches!(self, Toggle | Theme | Choices(_))
    }

    pub(super) fn portable(self, value: &Value, home: &Path, remote: bool) -> Option<Value> {
        match self {
            Toggle | ReviewedToggle => value.as_bool().map(Value::Bool),
            Days => value.as_u64().filter(|n| *n <= 36500).map(|n| json!(n)),
            Theme => {
                let text = value.as_str()?;
                (text.len() <= 96
                    && safe(text)
                    && text
                        .chars()
                        .all(|c| c.is_alphanumeric() || " -_".contains(c)))
                .then(|| value.clone())
            }
            Choices(list) | Access(list) => list.contains(&value.as_str()?).then(|| value.clone()),
            Directory => directory(value.as_str()?, home, remote).map(Value::String),
            Rules | Directories => {
                let values = value.as_array()?;
                if values.len() > 256 {
                    return None;
                }
                let mut seen = BTreeSet::new();
                let mut out = Vec::new();
                for item in values {
                    let text = item.as_str()?;
                    let item = if self == Directories {
                        directory(text, home, remote)?
                    } else {
                        let normalized = text.replace('\\', "/").to_lowercase();
                        let user = crate::native_settings::conventional_path(home);
                        if !safe(text)
                            || text == "Artifact"
                            || normalized
                                .contains(&user.to_str()?.replace('\\', "/").to_lowercase())
                            || normalized.contains("/users/")
                            || normalized.contains("/home/")
                        {
                            return None;
                        }
                        text.to_owned()
                    };
                    if !seen.insert(item.clone()) {
                        return None;
                    }
                    out.push(Value::String(item));
                }
                Some(Value::Array(out))
            }
        }
    }

    pub(super) fn native(self, value: &Value, home: &Path) -> Option<Value> {
        let expand = |v: &Value| {
            let mut path = home.to_owned();
            path.extend(v.as_str()?.strip_prefix(HOME)?.split('/'));
            Some(Value::String(path.to_str()?.to_owned()))
        };
        match self {
            Directory => expand(value),
            Directories => value
                .as_array()?
                .iter()
                .map(expand)
                .collect::<Option<Vec<_>>>()
                .map(Value::Array),
            _ => Some(value.clone()),
        }
    }
}

pub(super) fn union(first: &Value, second: &Value) -> Value {
    let mut seen = BTreeSet::new();
    let values = [first, second]
        .into_iter()
        .flat_map(|v| v.as_array().unwrap())
        .filter(|v| seen.insert(v.as_str().unwrap()))
        .cloned()
        .collect();
    Value::Array(values)
}

pub(super) fn label(value: Option<&Value>) -> Option<Vec<String>> {
    value.map(|v| {
        let display = |item: &Value| match item.as_str() {
            Some(s) => s.replace(HOME, "~/"),
            None => item.to_string(),
        };
        match v.as_array() {
            Some(values) if !values.is_empty() => values.iter().map(display).collect(),
            _ => vec![display(v)],
        }
    })
}
