use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use std::{
    io::{self, Read, StdoutLock, Write},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_INPUT: u64 = 8 * 1024 * 1024;
const MAX_OUTPUT: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Rejected {
    status: u16,
    retryable: bool,
    retry_after: Option<u64>,
}

impl Rejected {
    pub fn new(status: u16) -> Self {
        Self {
            status,
            retryable: false,
            retry_after: None,
        }
    }

    pub fn unauthorized() -> Self {
        Self {
            retryable: true,
            ..Self::new(401)
        }
    }

    pub fn rate_limited() -> Self {
        Self {
            retry_after: Some(30),
            ..Self::new(429)
        }
    }
}

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Copilot returned HTTP {}", self.status)
    }
}

impl std::error::Error for Rejected {}

pub fn read_input() -> Result<Value> {
    let mut input = Vec::new();
    io::stdin()
        .lock()
        .take(MAX_INPUT + 1)
        .read_to_end(&mut input)?;
    ensure!(input.len() as u64 <= MAX_INPUT, Rejected::new(413));
    nextjson::from_slice(&input).map_err(|_| Rejected::new(400).into())
}

pub struct Turn {
    pub model: String,
    pub effort: Option<String>,
    pub prompt: String,
    pub stream: bool,
}

impl Turn {
    pub fn parse(value: &Value) -> Result<Self> {
        let invalid = || Rejected::new(400);
        let object = value.as_object().ok_or_else(invalid)?;
        ensure!(
            object.keys().all(|key| matches!(
                key,
                "model" | "stream" | "stream_options" | "messages" | "reasoning_effort"
            )),
            invalid()
        );
        let model = value
            .get("model")
            .and_then(Value::as_str)
            .filter(|model| !model.is_empty())
            .ok_or_else(invalid)?;
        let stream = object
            .get("stream")
            .map(|v| v.as_bool().ok_or_else(invalid))
            .transpose()?
            .unwrap_or(false);
        let effort = match value.get("reasoning_effort") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let effort = value.as_str().ok_or_else(invalid)?;
                ensure!(
                    matches!(effort, "low" | "medium" | "high" | "xhigh" | "max"),
                    invalid()
                );
                Some(effort.to_owned())
            }
        };
        let messages = value
            .get("messages")
            .and_then(Value::as_array)
            .ok_or_else(invalid)?;
        ensure!(
            messages
                .last()
                .is_some_and(|message| text_field(message, "role") == Some("user")),
            invalid()
        );
        let messages = messages
            .iter()
            .map(|message| {
                let role = text_field(message, "role").ok_or_else(invalid)?;
                ensure!(
                    matches!(role, "system" | "developer" | "user" | "assistant"),
                    invalid()
                );
                let content = match message.get("content") {
                    Some(Value::String(text)) => text.clone(),
                    Some(Value::Array(parts)) => parts
                        .iter()
                        .map(|part| {
                            if text_field(part, "type") == Some("text") {
                                text_field(part, "text").ok_or_else(invalid)
                            } else {
                                Err(invalid())
                            }
                        })
                        .collect::<std::result::Result<Vec<_>, _>>()?
                        .join("\n"),
                    _ => return Err(invalid().into()),
                };
                Ok(json!({"role":role,"content":content}))
            })
            .collect::<Result<Vec<_>>>()?;
        let prompt = if messages.len() == 1 {
            format!(
                "Answer this user request.\n{}",
                messages[0]["content"].as_str().expect("converted text")
            )
        } else {
            format!(
                "Continue the following conversation and answer the final user message. The JSON contains the messages and their roles.\n{}",
                json!(messages)
            )
        };
        Ok(Self {
            model: model.to_owned(),
            effort,
            prompt,
            stream,
        })
    }
}

pub(crate) fn text_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

pub struct Output {
    writer: StdoutLock<'static>,
    started: bool,
}

impl Output {
    pub fn new() -> Self {
        Self {
            writer: io::stdout().lock(),
            started: false,
        }
    }

    pub fn started(&self) -> bool {
        self.started
    }

    pub fn rejected(&mut self, error: Rejected) -> Result<()> {
        self.header(error)?;
        Ok(())
    }

    fn header(&mut self, status: Rejected) -> Result<()> {
        let mut header =
            json!({ "version": 1, "status": status.status, "retryable": status.retryable });
        if let Some(retry) = status.retry_after {
            header
                .as_object_mut()
                .expect("header object")
                .insert("retry_after".into(), retry.into());
        }
        self.started = true;
        writeln!(self.writer, "{header}")?;
        self.writer.flush()?;
        Ok(())
    }

    pub fn control(&mut self, value: &Value) -> Result<()> {
        self.header(Rejected::new(200))?;
        write!(self.writer, "{value}")?;
        self.writer.flush()?;
        Ok(())
    }
}

pub struct Completion<'a> {
    out: &'a mut Output,
    turn: &'a Turn,
    id: String,
    created: u64,
    sent: String,
}

impl<'a> Completion<'a> {
    pub fn new(out: &'a mut Output, turn: &'a Turn) -> Self {
        Self {
            out,
            turn,
            id: format!("chatcmpl-{}", uuid::Uuid::new_v4()),
            created: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            sent: String::new(),
        }
    }

    fn chunk(&mut self, delta: Value, finish: Option<&str>) -> Result<()> {
        let value = json!({
            "id": self.id, "object": "chat.completion.chunk", "model": self.turn.model,
            "created": self.created, "choices":[{"index":0,"delta":delta,"finish_reason":finish}],
        });
        write!(self.out.writer, "data: {value}\n\n")?;
        self.out.writer.flush()?;
        Ok(())
    }

    pub fn delta(&mut self, text: &str) -> Result<()> {
        if !self.turn.stream || text.is_empty() {
            return Ok(());
        }
        ensure!(
            self.sent.len() + text.len() <= MAX_OUTPUT,
            "Copilot reply exceeds the output limit"
        );
        if !self.out.started() {
            self.out.header(Rejected::new(200))?;
            self.chunk(json!({"role":"assistant"}), None)?;
        }
        self.chunk(json!({"content":text}), None)?;
        self.sent.push_str(text);
        Ok(())
    }

    pub fn finish(mut self, text: &str) -> Result<()> {
        ensure!(
            !text.is_empty() && text.len() <= MAX_OUTPUT,
            "Copilot returned an empty or oversized reply"
        );
        if !self.turn.stream {
            return self.out.control(&json!({
                "id": self.id, "object": "chat.completion", "model": self.turn.model,
                "created": self.created, "choices":[{"index":0,"message":{"role":"assistant","content":text},"finish_reason":"stop"}],
            }));
        }
        let remaining = text
            .strip_prefix(&self.sent)
            .context("Copilot stream disagreed with final response")?;
        self.delta(remaining)?;
        self.chunk(json!({}), Some("stop"))?;
        self.out.writer.write_all(b"data: [DONE]\n\n")?;
        self.out.writer.flush()?;
        Ok(())
    }
}
