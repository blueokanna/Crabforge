use super::*;
use crate::{agents::NativeAgent, config::AccountSubscription};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Profile {
    Managed,
    Linked([u8; 32]),
    Disconnected,
}

impl Profile {
    // Keep the selection and the queue revision in a single atomic write.
    // Existing 16-byte revisions always identify the isolated managed profile.
    pub(super) fn load(root: &Path) -> Result<(Option<[u8; 16]>, Self)> {
        let bytes = match crate::config::read_limited(&root.join("codex-authorization.id"), 64) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((None, Self::Managed)),
            Err(e) => return Err(e.into()),
        };
        let (id, selection) = bytes
            .split_first_chunk::<16>()
            .context("invalid Codex authorization revision")?;
        let profile = match selection {
            b"" => Self::Managed,
            b"disconnected" => Self::Disconnected,
            _ => Self::Linked(
                selection
                    .strip_prefix(b"linked:")
                    .and_then(|s| s.try_into().ok())
                    .context("invalid Codex account selection")?,
            ),
        };
        Ok((Some(*id), profile))
    }

    pub(super) fn save(self, root: &Path) -> Result<()> {
        let mut bytes = vec![0; 16];
        getrandom::fill(&mut bytes)
            .map_err(|_| anyhow::anyhow!("could not create Codex authorization revision"))?;
        match self {
            Self::Managed => (),
            Self::Disconnected => bytes.extend_from_slice(b"disconnected"),
            Self::Linked(key) => {
                bytes.extend_from_slice(b"linked:");
                bytes.extend_from_slice(&key);
            }
        }
        crate::config::replace_contents(&root.join("codex-authorization.id"), &bytes, None)
    }
}

fn local_home() -> Result<PathBuf> {
    NativeAgent::Codex
        .home()
        .filter(|p| p.is_absolute())
        .context("Codex requires an absolute home directory")
}

fn session_fingerprint(response: &Value) -> Result<Option<[u8; 32]>> {
    let sessions = response
        .get("sessions")
        .and_then(Value::as_array)
        .context("invalid Codex sessions")?;
    let mut active = sessions
        .iter()
        .filter(|s| s.get("isActive").and_then(Value::as_bool) == Some(true));
    let Some(session) = active.next() else {
        ensure!(
            response.get("activeSessionId").is_none_or(Value::is_null),
            "missing active Codex session"
        );
        return Ok(None);
    };
    let id = session
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    ensure!(
        active.next().is_none()
            && id.is_some()
            && id == response.get("activeSessionId").and_then(Value::as_str),
        "ambiguous Codex session"
    );
    let field = |key: &str| {
        session
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
    };
    let user = field("userId").context("missing Codex user ID")?;
    let workspace = field("selectedWorkspaceAccountId").context("missing Codex workspace ID")?;
    let mut hash = Sha256::new();
    hash.update(b"codex-session\0");
    hash.update(user.as_bytes());
    hash.update([0]);
    hash.update(workspace.as_bytes());
    Ok(Some(hash.finalize().into()))
}

fn legacy_fingerprint(account: &Value) -> Option<[u8; 32]> {
    if account.get("type")?.as_str()? != "chatgpt" {
        return None;
    }
    let email = account.get("email")?.as_str()?.trim();
    if email.is_empty() {
        return None;
    }
    let workspace = account
        .get("workspaceName")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut hash = Sha256::new();
    hash.update(email.as_bytes());
    hash.update([0]);
    hash.update(workspace.as_bytes());
    Some(hash.finalize().into())
}

#[derive(NsonSerialize)]
pub struct LocalStatus {
    pub linked: bool,
    pub disconnected: bool,
    pub available: bool,
    pub failed: bool,
    pub plan: Option<String>,
}

pub async fn local_status(root: &Path) -> Result<LocalStatus> {
    let (_, profile) = Profile::load(root)?;
    let mut status = LocalStatus {
        linked: matches!(profile, Profile::Linked(_)),
        disconnected: profile == Profile::Disconnected,
        available: false,
        failed: false,
        plan: None,
    };
    let home = local_home()?;
    if !home.is_dir() {
        return Ok(status);
    }
    let login = match chatgpt_login(&home).await {
        Ok(login) => login,
        Err(_) => {
            status.failed = true;
            return Ok(status);
        }
    };
    if login == Some(false) || (!status.linked && login == Some(true)) {
        status.available = login == Some(true);
        return Ok(status);
    }
    match timeout(RPC_TIMEOUT, async {
        Server::start_with_home(root, Some(&home))
            .await?
            .local_identity(login, &mut status.plan)
            .await
    })
    .await
    {
        Ok(Ok(Some(key))) => status.available = !status.linked || profile == Profile::Linked(key),
        Ok(Ok(None)) => (),
        _ => status.failed = true,
    }
    Ok(status)
}

async fn chatgpt_login(home: &Path) -> Result<Option<bool>> {
    let mut command = Server::command()?;
    command
        .args(["login", "status"])
        .env("CODEX_HOME", home)
        .current_dir(home)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let Ok(Ok(output)) = timeout(Duration::from_secs(4), command.output()).await else {
        return Ok(None);
    };
    for bytes in [&output.stdout, &output.stderr] {
        for line in String::from_utf8_lossy(bytes).lines().map(str::trim) {
            if output.status.success() && line.eq_ignore_ascii_case("Logged in using ChatGPT") {
                return Ok(Some(true));
            }
            if line.eq_ignore_ascii_case("Not logged in")
                || line.starts_with("Logged in using an API key")
            {
                return Ok(Some(false));
            }
        }
    }
    Ok(None)
}

pub async fn link_local(root: &Path) -> Result<()> {
    let _guard = authorization_lock(root)?;
    let home = local_home()?;
    let mut server = Server::start_with_home(root, Some(&home)).await?;
    let key = server
        .local_key()
        .await?
        .context("sign in with ChatGPT in Codex first")?;
    if let Profile::Linked(previous) = Profile::load(root)?.1 {
        ensure!(
            previous == key,
            "disconnect the previous Codex account first"
        );
    }
    server.linked_account = Some(key);
    let catalog = timeout(Duration::from_secs(60), server.models())
        .await
        .context("Codex model directory timed out")??;
    crate::catalog::sync_subscription_models(root, AccountSubscription::Codex, catalog)?;
    Profile::Linked(key).save(root)
}

impl Server {
    pub(super) async fn local_key(&mut self) -> Result<Option<[u8; 32]>> {
        let login = chatgpt_login(&local_home()?).await?;
        self.local_identity(login, &mut None).await
    }

    async fn local_identity(
        &mut self,
        login: Option<bool>,
        plan: &mut Option<String>,
    ) -> Result<Option<[u8; 32]>> {
        if login == Some(false) {
            return Ok(None);
        }
        // account/read can block on remote workspace routing. A confirmed ChatGPT
        // login and the active local session identify the user and workspace offline.
        if login == Some(true)
            && let Some(sessions) = self
                .call_if_supported(
                    "accountSession/list",
                    json!({"refreshWorkspaceMetadata":false}),
                    None,
                )
                .await?
        {
            return session_fingerprint(&sessions);
        }
        let account = self.account().await?;
        *plan = account
            .get("planType")
            .and_then(Value::as_str)
            .filter(|plan| !matches!(*plan, "" | "unknown") && plan.len() <= 48)
            .map(str::to_owned);
        Ok(legacy_fingerprint(&account))
    }

    pub(super) async fn isolate_thread(&mut self, config: &mut Value) -> Result<()> {
        // Codex merges TOML tables. An empty mcp_servers table leaves user entries enabled.
        let effective = self
            .call("config/read", json!({"includeLayers":false}), None)
            .await?;
        let current = effective
            .get("config")
            .and_then(Value::as_object)
            .context("missing Codex configuration")?;
        let mut disabled = nextjson::Map::new();
        if let Some(servers) = current.get("mcp_servers").filter(|v| !v.is_null()) {
            for name in servers
                .as_object()
                .context("invalid Codex MCP configuration")?
                .keys()
            {
                disabled.insert(name.to_owned(), json!({"enabled":false}));
            }
        }
        config
            .as_object_mut()
            .context("missing Codex thread configuration")?
            .insert("mcp_servers".into(), Value::Object(disabled));
        Ok(())
    }

    pub(super) async fn start(root: &Path) -> Result<Self> {
        match Profile::load(root)?.1 {
            Profile::Managed => Self::start_with_home(root, None).await,
            Profile::Linked(key) => {
                let mut server = Self::start_with_home(root, Some(&local_home()?)).await?;
                server.linked_account = Some(key);
                Ok(server)
            }
            Profile::Disconnected => bail!("connect a ChatGPT subscription in Crabforge first"),
        }
    }
}
