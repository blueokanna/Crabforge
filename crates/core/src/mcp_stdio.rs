//! Newline-delimited JSON-RPC framing shared by the local MCP servers.
use anyhow::{Result, ensure};
use nextjson::{Value, json};
use std::io::{BufRead, Read, Write};

const MAX_MESSAGE: usize = 1024 * 1024;
pub(crate) const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub(crate) fn valid_id(id: &Value) -> bool {
    id.as_str().is_some_and(|s| s.len() <= 1024)
        || id.as_number().is_some_and(|number| !number.is_f64())
}

/// A tool request cannot double as an RPC reply. Use the same envelope and
/// ID rules for local stdio, HTTP and cancellation notifications.
pub(crate) fn request_method(input: &Value) -> Option<&str> {
    let method = input.get("method")?.as_str()?;
    (input.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
        && (1..=128).contains(&method.len())
        && input.get("error").is_none()
        && input.get("result").is_none()
        && input.get("id").is_none_or(valid_id)
        && input
            .get("params")
            .is_none_or(|v| v.is_null() || v.is_object()))
    .then_some(method)
}

pub(crate) fn serve(
    mut input: impl BufRead,
    mut output: impl Write,
    message: impl Fn(&Value) -> Option<Value>,
) -> Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut input)
            .take((MAX_MESSAGE + 1) as u64)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        ensure!(line.len() <= MAX_MESSAGE, "MCP message exceeds 1 MiB");
        let response = match crate::json::unique_object(&line) {
            Some(input) => message(&input),
            None => Some(rpc_error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}

pub(crate) fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
