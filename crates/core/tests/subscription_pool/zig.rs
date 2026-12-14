//! Exercise the packaged ACP adapters against an offline CLI in this test process.
use super::*;
use std::{
    io::BufRead,
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn runtime() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let workspace = env::current_dir()?;
    let provider = workspace.parent().unwrap().file_name().unwrap();
    let has = |arg: &str| args.iter().any(|v| v == arg);
    match provider.to_str().unwrap() {
        "workbuddy" => ensure!(has("--strict-mcp-config") && has("--disallowedTools")),
        "qoder" => ensure!(
            has("--strict-mcp-config") && args.ends_with(&["--tools".into(), String::new()])
        ),
        "trae" => ensure!(args == ["--permission-mode", "default", "acp", "serve"]),
        "kiro" => ensure!(has("--agent-engine=v3") && has("--workspace-trust=untrusted")),
        _ => anyhow::bail!("unexpected ACP working directory"),
    }
    ensure!(env::var_os("OPENAI_API_KEY").is_none());
    let home = Path::new(&env::var_os("HOME").unwrap()).canonicalize()?;
    ensure!(home == workspace.parent().unwrap().join("home").canonicalize()?);
    let mut selected = false;
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let req: Value = nextjson::from_str(&line?).map_err(anyhow::Error::msg)?;
        let params = &req["params"];
        let result = match req["method"].as_str().unwrap() {
            "initialize" => {
                ensure!(params["clientCapabilities"] == json!({}));
                json!({"protocolVersion":1,"agentCapabilities":{"_meta":{"kiro":{"extensionMethods":["_kiro/account/getUsage"]}}}})
            }
            "session/new" => {
                ensure!(params["mcpServers"] == json!([]));
                json!({"sessionId":"local","configOptions":[{"type":"select","category":"model","id":"selector","currentValue":"default","options":[{"value":"chosen"}]}]})
            }
            "_kiro/account/getUsage" if provider == "kiro" => {
                json!({"usageBreakdownList":[{"resourceType":"CREDIT","usageLimit":20,"currentUsage":5}]})
            }
            "session/set_config_option" => {
                ensure!(
                    params["configId"] == json!("selector") && params["value"] == json!("chosen")
                );
                selected = true;
                json!({"configOptions":[{"type":"select","category":"model","id":"selector","currentValue":"chosen"}]})
            }
            "session/prompt" => {
                ensure!(selected && params["sessionId"] == json!("local"));
                ensure!(params.pointer("/prompt/0/text") == Some(&json!("test prompt")));
                let update = json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"confirmed"}});
                writeln!(
                    out,
                    "{}",
                    json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"local","update":update}})
                )?;
                json!({"stopReason":"end_turn"})
            }
            other => anyhow::bail!("unexpected ACP method {other}"),
        };
        writeln!(
            out,
            "{}",
            json!({"jsonrpc":"2.0","id":req["id"],"result":result})
        )?;
        out.flush()?;
    }
    Ok(())
}

pub(super) fn check(directory: &Path) -> Result<()> {
    let root = tempfile::tempdir()?;
    for provider in ["workbuddy", "qoder", "trae", "kiro"] {
        let account = root.path().join(provider);
        fs::create_dir(&account)?;
        let binary = directory.join(format!("crabforge-{provider}{}", env::consts::EXE_SUFFIX));
        let call = |operation: &str, input: Value| -> Result<String> {
            let mut child = Command::new(&binary)
                .arg(env::current_exe()?)
                .arg(operation)
                .env_clear()
                .envs(
                    ["SystemRoot", "WINDIR", "TEMP", "TMP", "TMPDIR", "PATH"]
                        .iter()
                        .filter_map(|key| env::var_os(key).map(|v| (*key, v))),
                )
                .env("OPENAI_API_KEY", "fixture-parent-only")
                .env("CRABFORGE_SUBSCRIPTION_DIRECTORY", &account)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            writeln!(child.stdin.take().unwrap(), "{input}")?;
            let output = child.wait_with_output()?;
            let reply = String::from_utf8(output.stdout)?;
            let (head, body) = reply.split_once('\n').unwrap_or_default();
            let head: Value = nextjson::from_str(head).map_err(anyhow::Error::msg)?;
            ensure!(
                output.status.success() && head["status"] == json!(200),
                "{provider} {operation}: {reply}"
            );
            Ok(body.to_owned())
        };
        let inspect = || {
            nextjson::from_str::<Value>(&call("inspect", json!({}))?).map_err(anyhow::Error::msg)
        };
        let status = inspect()?;
        ensure!(status["models"] == json!(["chosen"]));
        if provider == "kiro" {
            ensure!(
                status
                    .pointer("/quotas/0/remaining_percent")
                    .and_then(Value::as_f64)
                    == Some(75.0)
            );
        } else {
            ensure!(status["quotas"] == json!([]));
        }
        let stream = call(
            "complete",
            json!({"model":"chosen","stream":true,"messages":[{"role":"user","content":"test prompt"}]}),
        )?;
        ensure!(
            stream.contains("\"content\":\"confirmed\"") && stream.ends_with("data: [DONE]\n\n")
        );
        call("logout", json!({}))?;
        ensure!(inspect()?["connected"] == json!(false));
        call("login", json!({}))?;
        ensure!(inspect()?["connected"] == json!(true));
        println!("{provider} passed offline ACP checks");
    }
    Ok(())
}
