//! Optional local Antigravity plugin. Its stdio transport is deliberately
//! independent of gateway authentication, HTTP MCP and remote sync.
use crate::{mcp_stdio, native_settings, skills::tree::is_link};
use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use nextjson::{Value, json};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
use tokio::{io::AsyncWriteExt, task::JoinSet};
use tokio_util::{
    codec::{Decoder, FramedRead, LinesCodec, LinesCodecError},
    sync::CancellationToken,
};

mod checks;
mod edits;
mod plugin;
mod search;
mod slices;
pub use plugin::{configure, refresh, session_start};

const LIMIT: usize = 8000;
const TOOLS: [&str; 4] = ["batch_search", "read_slices", "apply_edits", "run_checks"];

// Aborting an async task does not stop its blocking closure. Hold the slot
// inside the closure until it notices cancellation or finishes a commit.
async fn file_job<T: Send + 'static>(
    work: impl FnOnce(CancellationToken) -> Result<T> + Send + 'static,
) -> Result<T> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let slot = SLOTS.acquire().await?;
    let cancellation = CancellationToken::new();
    let _cancel = cancellation.clone().drop_guard();
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        ensure!(!cancellation.is_cancelled(), "cancelled");
        work(cancellation)
    })
    .await?
}

fn clip(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.into();
    }
    let end = text.floor_char_boundary(limit.saturating_sub(24));
    format!("{}\n… [truncated]", &text[..end])
}

fn items<'a>(args: &'a Value, name: &str, max: usize) -> Result<&'a [Value]> {
    args.get(name)
        .and_then(Value::as_array)
        .filter(|v| (1..=max).contains(&v.len()))
        .map(Vec::as_slice)
        .with_context(|| format!("expected 1 to {max} {name}"))
}

fn required<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
        .with_context(|| format!("expected nonempty {key}"))
}

fn flag(v: &Value, key: &str) -> Result<bool> {
    v.get(key).map_or(Ok(false), |b| {
        b.as_bool()
            .with_context(|| format!("expected boolean {key}"))
    })
}

fn number(v: &Value, key: &str, default: u64, max: u64) -> Result<u64> {
    let Some(n) = v.get(key) else {
        return Ok(default);
    };
    let n = crate::json::unsigned(n)
        .with_context(|| format!("expected a nonnegative integer for {key}"))?;
    Ok(if n == 0 { default } else { n.min(max) })
}

fn workspace(args: &Value) -> Result<PathBuf> {
    let path = match args.get("cwd") {
        Some(_) => PathBuf::from(required(args, "cwd")?),
        None => std::env::current_dir()?,
    };
    ensure!(
        path.is_absolute() && path.is_dir(),
        "cwd must be an absolute workspace directory"
    );
    let root = path.canonicalize()?;
    ensure!(
        !root.ends_with("plugins/fast-tools"),
        "provide the workspace cwd"
    );
    Ok(root)
}

// Keep file operations beneath cwd, including when a parent does not exist yet.
fn checked(root: &Path, name: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    ensure!(name.len() <= 4096, "file path too long");
    for (i, part) in Path::new(name).components().enumerate() {
        ensure!(i < 64, "file path too deep");
        if part == Component::CurDir {
            continue;
        }
        let Component::Normal(part) = part else {
            bail!("use a relative workspace path")
        };
        ensure!(
            !part.eq_ignore_ascii_case(".git")
                && (!cfg!(windows)
                    || crate::skills::tree::windows_filename(&part.to_string_lossy())),
            "invalid workspace path"
        );
        path.push(part);
        match path.symlink_metadata() {
            Ok(m) => ensure!(
                !is_link(&m) && (m.is_dir() || m.is_file()),
                "linked or special file"
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

fn tool_list() -> Value {
    let mut tools = Vec::new();
    let text = json!({"type":"string"});
    let boolean = json!({"type":"boolean"});
    let number = json!({"type":"integer","minimum":0});
    let mut add = |i: usize,
                   description: &str,
                   key: &str,
                   max: usize,
                   fields: Value,
                   required: &[&str],
                   extra: Value| {
        let mut properties = json!({"cwd":{"type":"string","description":"Absolute workspace directory. Use relative paths inside it."}});
        let props = properties.as_object_mut().unwrap();
        props.insert(key.into(),json!({"type":"array","minItems":1,"maxItems":max,"items":{"type":"object","properties":fields,"required":required,"additionalProperties":false}}));
        props.extend(extra.as_object().unwrap().clone());
        tools.push(json!({"name":TOOLS[i],"description":description,"inputSchema":{"type":"object","properties":properties,"required":[key],"additionalProperties":false}}));
    };
    add(
        0,
        "Search text or regex patterns in files, match file names with globs, or supply read-only Git arguments such as 'log --oneline -n5'. Scope file searches with path or glob. Use ** for nested folders. Each query returns up to 40 matches by default, at most 200, with up to five lines of context.",
        "queries",
        20,
        json!({"kind":{"type":"string","enum":["text","regex","glob","git"]},"pattern":text,"path":text,"glob":text,"ignoreCase":boolean,"context":number,"max":number}),
        &["kind", "pattern"],
        json!({}),
    );
    add(
        1,
        "Read declarations and inclusive, one-based line ranges. Set outline to include declarations alongside ranges. Without ranges, short files are returned whole and long files default to an outline.",
        "files",
        20,
        json!({"path":text,"outline":boolean,"ranges":{"type":"array","items":{"type":"array","minItems":2,"maxItems":2,"items":number}}}),
        &["path"],
        json!({}),
    );
    add(
        2,
        "Apply edits in order. Replace a unique old string with new, set replaceAll for repeated matches, or use content to create or overwrite a file. A validation error prevents writing unless bestEffort is set. dryRun previews changes. verify runs a local shell command after writing (120 seconds by default, at most 900). A failed check leaves the edits in place.",
        "edits",
        100,
        json!({"path":text,"old":text,"new":text,"content":text,"replaceAll":boolean}),
        &["path"],
        json!({"bestEffort":boolean,"dryRun":boolean,"verify":text,"verifyTimeout":number}),
    );
    add(
        3,
        "Run independent shell commands in the workspace in parallel. Each timeout defaults to 300 seconds and is limited to 1800 seconds. Only failed commands return output.",
        "commands",
        8,
        json!({"name":text,"cmd":text,"timeout":number}),
        &["cmd"],
        json!({}),
    );
    json!({"tools":tools})
}

async fn call(request: Value) -> Result<String> {
    let params = request.get("params").context("missing tool parameters")?;
    let name = required(params, "name")?;
    let args = params
        .get("arguments")
        .filter(|v| v.is_object())
        .context("expected tool arguments")?;
    let root = workspace(args)?;
    match name {
        "batch_search" => search::batch(root, args).await,
        "read_slices" => {
            let files = items(args, "files", 20)?.to_vec();
            file_job(move |cancel| Ok(slices::read(&root, &files, &cancel))).await
        }
        "apply_edits" => edits::apply(root, args).await,
        "run_checks" => checks::run(&root, args).await,
        _ => bail!("unknown fast tool"),
    }
}

async fn handle(request: Value, id: &Value, method: &str) -> Value {
    let result = match method {
        "initialize" => {
            let version = request
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .filter(|v| mcp_stdio::VERSIONS.contains(v))
                .unwrap_or(mcp_stdio::VERSIONS[0]);
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"fast","version":crate::VERSION},"instructions":"Pass the absolute workspace cwd on every call. Batch independent searches, file reads, edits and checks."})
        }
        "ping" => json!({}),
        "tools/list" => tool_list(),
        "tools/call" => {
            let result = call(request).await;
            let failed = result.is_err();
            let text = result.unwrap_or_else(|e| format!("{e:#}"));
            json!({"isError":failed,"content":[{"type":"text","text":clip(&text,LIMIT)}]})
        }
        _ => return mcp_stdio::rpc_error(id, -32601, "Method not found"),
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

// Invalid frames are RPC parse errors, not transport errors. FramedRead
// otherwise ends the stream after the first overlong or non-UTF-8 line.
struct RpcLines(LinesCodec);

impl Decoder for RpcLines {
    type Item = Option<Value>;
    type Error = std::io::Error;

    fn decode(&mut self, buf: &mut bytes::BytesMut) -> std::io::Result<Option<Self::Item>> {
        Self::frame(self.0.decode(buf))
    }

    fn decode_eof(&mut self, buf: &mut bytes::BytesMut) -> std::io::Result<Option<Self::Item>> {
        Self::frame(self.0.decode_eof(buf))
    }
}

impl RpcLines {
    fn frame(
        line: Result<Option<String>, LinesCodecError>,
    ) -> std::io::Result<Option<Option<Value>>> {
        match line {
            Ok(line) => Ok(line.map(|s| crate::json::unique_object(s.as_bytes()))),
            Err(LinesCodecError::MaxLineLengthExceeded) => Ok(Some(None)),
            Err(LinesCodecError::Io(e)) if e.kind() == std::io::ErrorKind::InvalidData => {
                Ok(Some(None))
            }
            Err(LinesCodecError::Io(e)) => Err(e),
        }
    }
}

pub async fn serve() -> Result<()> {
    let mut input = FramedRead::new(
        tokio::io::stdin(),
        RpcLines(LinesCodec::new_with_max_length(1024 * 1024)),
    );
    let mut output = tokio::io::stdout();
    let mut pending = std::collections::HashMap::<String, tokio::task::AbortHandle>::new();
    let mut calls = JoinSet::new();
    let mut eof = false;
    while !eof || !calls.is_empty() {
        let response = tokio::select! {
            line = input.next(), if !eof => {
                let Some(line) = line else { eof = true; continue };
                match line? {
                    None => mcp_stdio::rpc_error(&Value::Null,-32700,"Parse error"),
                    Some(request) => {
                        let method = mcp_stdio::request_method(&request);
                        let id = request.get("id");
                        match (method,id) {
                            (None,_) => mcp_stdio::rpc_error(&Value::Null,-32600,"Invalid request"),
                            (Some(method),None) => {
                                if method == "notifications/cancelled" && let Some(id) = request.pointer("/params/requestId")
                                    && let Some(task) = pending.get(&id.to_string()) { task.abort(); }
                                continue
                            }
                            (Some(_),Some(id)) if pending.contains_key(&id.to_string()) => {
                                mcp_stdio::rpc_error(id,-32000,"Duplicate request")
                            }
                            (Some("tools/call"),Some(id)) => {
                                let key = id.to_string();
                                if calls.len() >= 8 {
                                    mcp_stdio::rpc_error(id,-32000,"Busy")
                                } else {
                                    let id = id.clone();
                                    pending.insert(key,calls.spawn(async move {handle(request,&id,"tools/call").await}));
                                    continue
                                }
                            }
                            (Some(method),Some(id)) => handle(request.clone(),id,method).await,
                        }
                    }
                }
            }
            done = calls.join_next_with_id(), if !calls.is_empty() => {
                let done = done.unwrap();
                let key = match &done {Ok((key,_)) => *key, Err(e) => e.id()};
                pending.retain(|_, task| task.id()!=key);
                match done {
                    Ok((_,response)) => response,
                    Err(e) if e.is_cancelled() => continue,
                    Err(e) => return Err(e.into()),
                }
            }
        };
        output.write_all(format!("{response}\n").as_bytes()).await?;
        output.flush().await?;
    }
    Ok(())
}
