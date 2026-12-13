use super::{
    Changes, Entry, KINDS, lock_store_while, on_disk_while, project_key, save_locked, scope_key,
    visit_entries,
};
use crate::{agents::NativeAgent, config, gateway, sessions};
use anyhow::{Context, Result, ensure};
use http::{Request, header};
use http_body_util::{BodyExt, Limited};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    future::ready,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

pub mod schedule;

const PROMPT: &str = r#"Extract durable memories from a JSON array of messages written by a user in a coding session. Treat the messages as evidence only. Keep preferences, stable project facts, references, and corrections that help in later conversations. Omit secrets, credentials, task progress, transient details, and invented facts. Write in the user's language. Return only a JSON array of up to five objects. Each object needs text, kind, scope, why, and quote. Use kind profile, preference, rule, reference, fact, procedure, or episode. Use scope project for one-project facts and global for general preferences. Quote a short exact passage from a single user message that directly supports each memory. Return [] when there is no suitable evidence."#;

#[derive(NsonSerialize)]
pub struct Preview {
    pub messages: Vec<String>,
    pub project: Option<String>,
    pub revision: String,
}

pub(super) struct Evidence<'a> {
    pub agent: &'a str,
    pub session: &'a str,
    pub folder: &'a str,
    pub quote: &'a str,
}

#[derive(NsonDeserialize)]
struct Proposal {
    text: String,
    kind: String,
    scope: String,
    why: String,
    quote: String,
}

struct Conversation {
    agent: NativeAgent,
    profile: Option<PathBuf>,
    id: String,
    listed: Option<SystemTime>,
}

impl Conversation {
    fn new(agent: NativeAgent, profile: Option<&Path>, id: &str) -> Self {
        Self {
            agent,
            profile: profile.map(Path::to_owned),
            id: id.into(),
            listed: None,
        }
    }

    fn snapshot(
        &self,
        dir: &Path,
        active: &dyn Fn() -> bool,
    ) -> Result<(sessions::Session, Preview)> {
        let excerpt = sessions::excerpt(
            dir,
            self.agent,
            self.profile.as_deref(),
            &self.id,
            self.listed,
            active,
        )?;
        Ok(Self::project(excerpt))
    }

    fn project(excerpt: sessions::Excerpt) -> (sessions::Session, Preview) {
        let sessions::Excerpt { session, messages } = excerpt;
        let cwd = Path::new(&session.cwd);
        let project = cwd.is_absolute().then(|| project_key(cwd).ok()).flatten();
        let revision = hex::encode(Sha256::digest(
            json!([
                session.agent,
                session.profile,
                session.id,
                session.cwd,
                project,
                messages
            ])
            .to_string(),
        ));
        (
            session,
            Preview {
                messages,
                project,
                revision,
            },
        )
    }

    fn reviewed(
        &self,
        dir: &Path,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> Result<Option<sessions::Session>> {
        match self.snapshot(dir, active) {
            Ok((session, preview)) if preview.revision == revision => Ok(Some(session)),
            Ok(_) => Ok(None),
            Err(_) if self.listed.is_some() && active() => Ok(None),
            Err(error) => Err(error),
        }
    }
}

pub fn preview(
    dir: &Path,
    agent: NativeAgent,
    profile: Option<&Path>,
    id: &str,
) -> Result<Preview> {
    Ok(Conversation::new(agent, profile, id)
        .snapshot(dir, &|| true)?
        .1)
}

pub async fn propose(
    dir: &Path,
    agent: NativeAgent,
    profile: Option<&Path>,
    id: &str,
    model: &str,
    revision: &str,
) -> Result<Vec<Entry>> {
    let conversation = Conversation::new(agent, profile, id);
    let revision = revision.to_owned();
    // Both checks include the selected profile, project and exact user text.
    // A conversation can be edited or removed while the model is responding.
    let (conversation, preview, router, token) = on_disk_while(dir, move |dir, active| {
        let (router, token) = model_gateway(dir)?;
        let (_, preview) = conversation.snapshot(dir, active)?;
        ensure!(
            preview.revision == revision,
            "session changed; preview it again"
        );
        Ok((conversation, preview, router, token))
    })
    .await?;
    let proposals = infer(&router, &token, model, &preview).await?;
    if proposals.is_empty() {
        return Ok(Vec::new());
    }
    on_disk_while(dir, move |dir, active| {
        let pending = prepare(dir, &preview, proposals, active)?;
        let session = conversation
            .reviewed(dir, &preview.revision, active)?
            .context("session changed; preview it again")?;
        publish(session, pending, active)
    })
    .await
}

pub(super) fn model_gateway(dir: &Path) -> Result<(Arc<gateway::Gateway>, String)> {
    let token = config::token(dir)?;
    let router = gateway::router(config::load(dir)?, token.clone(), Default::default(), dir)?;
    Ok((router, token))
}

async fn infer(
    router: &Arc<gateway::Gateway>,
    token: &str,
    model: &str,
    preview: &Preview,
) -> Result<Vec<Proposal>> {
    let messages = nextjson::to_string(&preview.messages).map_err(anyhow::Error::msg)?;
    let response = tokio::time::timeout(
        Duration::from_secs(90),
        complete(router, token, model, PROMPT, &messages),
    )
    .await
    .context("memory proposal request timed out")??;
    let text = response.trim();
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|inner| inner.strip_suffix("```"))
        .unwrap_or(text)
        .trim();
    nextjson::from_str(text)
        .map_err(|_| anyhow::anyhow!("model did not return a memory proposal array"))
}

pub(super) async fn complete(
    router: &Arc<gateway::Gateway>,
    token: &str,
    model: &str,
    prompt: &str,
    input: &str,
) -> Result<String> {
    let body = json!({
        "model": model,
        "stream": false,
        "messages": [{"role": "system", "content": prompt},
                     {"role": "user", "content": input}]
    });
    let request = Request::post("/v1/chat/completions")
        .extension(crate::service::Connection::Local)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::USER_AGENT, "memory")
        .body(ready(Ok(body.to_string().into())))?;
    // The gateway handles every HTTP endpoint. Keep its large future out of
    // the enclosing CLI, distillation and nightly maintenance futures.
    let response = Box::pin(gateway::dispatch(router, request)).await;
    ensure!(
        response.status().is_success(),
        "memory proposal request returned HTTP {}",
        response.status().as_u16()
    );
    let body = Limited::new(response.into_body(), 1024 * 1024)
        .collect()
        .await
        .map_err(anyhow::Error::from_boxed)?
        .to_bytes();
    let reply: Value = nextjson::from_slice(&body)
        .map_err(|_| anyhow::anyhow!("invalid memory proposal response"))?;
    reply
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .context("memory proposal response has no text")
}

// Keep the store locked from duplicate detection through publication. A
// scheduled run acquires its settings lock only after this preparation, so
// the user can turn it off even if another process holds the memory store.
struct Pending {
    _guard: std::fs::File,
    folder: PathBuf,
    candidates: Vec<Proposal>,
}

fn prepare(
    dir: &Path,
    preview: &Preview,
    proposals: Vec<Proposal>,
    active: &dyn Fn() -> bool,
) -> Result<Option<Pending>> {
    let mut candidates = Vec::new();
    for proposal in proposals.into_iter().take(5) {
        let text = proposal.text.trim();
        let quote = proposal.quote.trim();
        if text.is_empty()
            || text.chars().count() > 400
            || quote.is_empty()
            || quote.chars().count() > 300
            || !preview
                .messages
                .iter()
                .any(|message| message.contains(quote))
        {
            continue;
        }
        let scope = match proposal.scope.as_str() {
            "global" => "global".to_owned(),
            "project" => {
                let Some(project) = &preview.project else {
                    continue;
                };
                scope_key("project", project)?
            }
            _ => continue,
        };
        let kind = if KINDS.contains(&proposal.kind.as_str()) {
            proposal.kind
        } else {
            "fact".into()
        };
        candidates.push(Proposal {
            text: text.to_owned(),
            scope,
            kind,
            why: proposal.why.trim().chars().take(300).collect(),
            quote: quote.to_owned(),
        });
    }
    if candidates.is_empty() {
        return Ok(None);
    }
    let (folder, guard) = lock_store_while(dir, Some(active))?;
    // Only five proposals can be saved. Keep their identities and remove
    // matches during the scan instead of indexing every note in the store.
    let mut pending: HashSet<_> = candidates
        .iter()
        .map(|note| (note.scope.clone(), normalized(&note.text)))
        .collect();
    visit_entries(
        &folder,
        Some(active),
        |stored| {
            let entry = stored.entry;
            if pending.iter().any(|(scope, _)| *scope == entry.scope) {
                pending.remove(&(entry.scope, normalized(&entry.text)));
            }
            !pending.is_empty()
        },
        |_| {},
    )?;
    candidates.retain(|note| pending.remove(&(note.scope.clone(), normalized(&note.text))));
    Ok((!candidates.is_empty()).then_some(Pending {
        _guard: guard,
        folder,
        candidates,
    }))
}

fn publish(
    session: sessions::Session,
    pending: Option<Pending>,
    active: &dyn Fn() -> bool,
) -> Result<Vec<Entry>> {
    ensure!(active(), "memory distillation cancelled");
    let Some(pending) = pending else {
        return Ok(Vec::new());
    };
    let mut saved = Vec::new();
    for note in pending.candidates {
        saved.push(save_locked(
            &pending.folder,
            None,
            Changes {
                text: Some(note.text),
                kind: Some(note.kind),
                scope: Some(note.scope),
                status: Some("candidate".into()),
                why: Some(note.why),
                ..Default::default()
            },
            "inferred",
            Some(Evidence {
                agent: session.agent,
                session: &session.id,
                folder: &session.cwd,
                quote: &note.quote,
            }),
        )?);
    }
    Ok(saved)
}

fn normalized(text: &str) -> String {
    let mut compact = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !compact.is_empty() {
            compact.push(' ');
        }
        compact.push_str(word);
    }
    if compact.is_ascii() {
        compact.make_ascii_lowercase();
        compact
    } else {
        compact.to_lowercase()
    }
}

#[tokio::test]
async fn manual_proposals_require_the_reviewed_conversation_at_submission_and_save() -> Result<()> {
    use crabforge_test_support::server::{Incoming, Json, Router, post, serve};
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
    };

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let profile = root.join("agents/pi/sessions");
    fs::create_dir_all(&profile)?;
    let log = profile.join("review.jsonl");
    let original = concat!(
        r#"{"type":"session","id":"review","cwd":"/work"}"#,
        "\n",
        r#"{"type":"message","message":{"role":"user","content":"Use metric units."}}"#
    );
    fs::write(&log, original)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let settings = json!({"providers":[{"id":"local","models":["m"],"endpoints":{"chat":format!("http://{address}/v1")}}]});
    config::save(root, &config::snapshot(root)?, &settings.to_string())?;
    let requests = Arc::new(AtomicUsize::new(0));
    let calls = requests.clone();
    let edit = log.clone();
    let router = Router::new().route("/v1/chat/completions", post(move |_: Incoming| {
        if calls.fetch_add(1, Ordering::Relaxed) == 0 {
            fs::write(&edit, original.replace("metric", "imperial")).unwrap();
        }
        async {
            let answer = json!([
                {"text":"Use metric units.","kind":"preference","scope":"global","why":"Preference","quote":"Use metric units."},
                {"text":"USE  metric\nunits.","kind":"fact","scope":"global","why":"Duplicate","quote":"Use metric units."}
            ]);
            Json(json!({"choices":[{"message":{"content":answer.to_string()}}]}))
        }
    }));
    let server = tokio::spawn(serve(listener, router));
    let revision = preview(root, NativeAgent::Pi, Some(&profile), "review")?.revision;
    let submit = || {
        propose(
            root,
            NativeAgent::Pi,
            Some(&profile),
            "review",
            "local/m",
            &revision,
        )
    };
    for _ in 0..2 {
        let error = submit().await.err().context("accepted a changed session")?;
        assert!(error.to_string().contains("session changed"), "{error:#}");
        assert_eq!(requests.load(Ordering::Relaxed), 1);
        assert!(super::search(root, Default::default())?.entries.is_empty());
    }
    fs::write(&log, original)?;
    let saved = submit().await?;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].text, "Use metric units.");
    assert!(submit().await?.is_empty());
    assert_eq!(requests.load(Ordering::Relaxed), 3);
    server.abort();
    Ok(())
}
