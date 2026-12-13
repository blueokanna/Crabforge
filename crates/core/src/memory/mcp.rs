use super::{
    Changes, Entry, KINDS, Query, lock_store_while, markdown_text, read_in, save_locked, scope_key,
    search_where,
};
use crate::mcp_stdio::{self, VERSIONS, rpc_error};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{NsonDeserialize, Value, json};
use std::{
    io::{BufRead, Write},
    path::Path,
};

#[derive(Default, NsonDeserialize)]
#[njson(default, deny_unknown_fields)]
struct Arguments {
    id: Option<String>,
    query: String,
    text: Option<String>,
    kind: Option<String>,
    scope: Option<String>,
    tags: Option<Vec<String>>,
    why: Option<String>,
    limit: Option<usize>,
}

pub(crate) struct Server<'a> {
    dir: &'a Path,
    active: Option<&'a dyn Fn() -> bool>,
    agent: Option<String>,
    project: Option<String>,
}

pub fn serve(
    dir: &Path,
    agent: Option<&str>,
    project_key: Option<&str>,
    input: impl BufRead,
    output: impl Write,
) -> Result<()> {
    let server = Server::new(dir, agent, project_key)?;
    mcp_stdio::serve(input, output, |message| server.message(message))
}

pub(crate) fn tools(project: Option<&str>) -> Vec<Value> {
    let tool = |name, description, mut properties: Value, required: &[&str], read_only| {
        if name != "memory_forget"
            && let Some(description) = project
        {
            properties.as_object_mut().unwrap().insert(
                "project".into(),
                json!({"type":"string","description":description}),
            );
        }
        json!({"name": name, "description": description,
               "inputSchema": {"type":"object","properties":properties,"required":required,"additionalProperties":false},
               "annotations": {"readOnlyHint":read_only,"openWorldHint":false}})
    };
    vec![
        tool(
            "memory_search",
            "Read active memories in your global, project and agent scopes.",
            json!({"query":{"type":"string"}, "kind":{"type":"string","enum":KINDS},
                   "scope":{"enum":["all","global","project","agent"]},
                   "tags":{"type":"array","items":{"type":"string"}},
                   "limit":{"type":"integer","minimum":1,"maximum":50}}),
            &[],
            true,
        ),
        tool(
            "memory_save",
            "Remember a single fact or preference. Use an ID to update an agent-created memory. Keep credentials out of memory.",
            json!({"text":{"type":"string","maxLength":2000}, "kind":{"type":"string","enum":KINDS},
                   "scope":{"enum":["global","project","agent"]}, "why":{"type":"string"},
                   "id":{"type":"string"}, "tags":{"type":"array","items":{"type":"string"}}}),
            &["text"],
            false,
        ),
        tool(
            "memory_forget",
            "Archive a memory by ID when the user asks to forget it.",
            json!({"id":{"type":"string"}}),
            &["id"],
            false,
        ),
        tool(
            "memory_context",
            "Show the agent and project scopes available to this MCP process.",
            json!({}),
            &[],
            true,
        ),
    ]
}

pub(crate) fn known_tool(name: &str) -> bool {
    matches!(
        name,
        "memory_search" | "memory_save" | "memory_forget" | "memory_context"
    )
}

impl<'a> Server<'a> {
    pub(crate) fn new(
        dir: &'a Path,
        agent: Option<&str>,
        project_key: Option<&str>,
    ) -> Result<Self> {
        Ok(Self {
            dir,
            active: None,
            agent: agent.map(|key| scope_key("agent", key)).transpose()?,
            project: project_key
                .map(|key| scope_key("project", key))
                .transpose()?,
        })
    }

    pub(crate) fn while_active(mut self, active: &'a dyn Fn() -> bool) -> Self {
        self.active = Some(active);
        self
    }

    fn message(&self, message: &Value) -> Option<Value> {
        let id = message.get("id");
        let method = message.get("method").and_then(Value::as_str);
        if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || method.is_none()
            || id.is_some_and(|id| !matches!(id, Value::String(_) | Value::Number(_)))
        {
            return Some(rpc_error(&Value::Null, -32600, "Invalid Request"));
        }
        let id = id?;
        let params = message.get("params");
        let result = match method? {
            "initialize" => {
                let version = params
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(Value::as_str);
                let Some(version) = version else {
                    return Some(rpc_error(id, -32602, "A protocol version is required"));
                };
                let version = VERSIONS
                    .iter()
                    .copied()
                    .find(|v| *v == version)
                    .unwrap_or(VERSIONS[0]);
                json!({"protocolVersion":version,"capabilities":{"tools":{}},
                       "serverInfo":{"name":"crabforge-memory","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools":tools(None)}),
            "tools/call" => {
                let name = params.and_then(|p| p.get("name")).and_then(Value::as_str);
                let Some(name) = name else {
                    return Some(rpc_error(id, -32602, "A tool name is required"));
                };
                if !known_tool(name) {
                    return Some(rpc_error(id, -32602, "Unknown tool"));
                }
                let response = self.call(
                    name,
                    params.and_then(|p| p.get("arguments")).cloned(),
                    || Ok(()),
                );
                match response {
                    Ok(value) => json!({"content":[{"type":"text","text":value.to_string()}]}),
                    Err(error) => {
                        json!({"content":[{"type":"text","text":error.to_string()}],"isError":true})
                    }
                }
            }
            _ => return Some(rpc_error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }

    fn scopes(&self) -> Vec<&str> {
        [
            Some("global"),
            self.project.as_deref(),
            self.agent.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn scope(&self, name: &str) -> Result<&str> {
        match name {
            "global" => Ok("global"),
            "project" => self
                .project
                .as_deref()
                .context("no project scope; set --project-key when starting the server"),
            "agent" => self
                .agent
                .as_deref()
                .context("no agent scope; set --agent when starting the server"),
            _ => bail!("invalid memory scope"),
        }
    }

    // The gateway can lose authorization while waiting for the store lock. Check
    // at commit and keep its policy guard alive until the write is durable.
    pub(crate) fn call<G>(
        &self,
        tool: &str,
        arguments: Option<Value>,
        before_write: impl FnOnce() -> Result<G>,
    ) -> Result<Value> {
        let args: Arguments = match arguments {
            Some(mut value) if value.is_object() => {
                let fields = value.as_object_mut().unwrap();
                if let Some(tags) = fields.get_mut("tags")
                    && let Some(text) = tags.as_str()
                {
                    *tags = json!(text.split([',', '，']).collect::<Vec<_>>());
                }
                if let Some(limit) = fields.get_mut("limit")
                    && let Some(text) = limit.as_str()
                {
                    *limit = json!(
                        text.trim()
                            .parse::<usize>()
                            .context("invalid memory limit")?
                    );
                }
                nextjson::from_value(value).map_err(anyhow::Error::msg)?
            }
            Some(_) => bail!("arguments must be an object"),
            None => Arguments::default(),
        };
        match tool {
            "memory_context" => Ok(json!({"scopes":self.scopes()})),
            "memory_search" => self.search(args),
            "memory_save" => self.save(args, before_write),
            "memory_forget" => self.forget(
                args.id.as_deref().context("memory ID is required")?,
                before_write,
            ),
            _ => bail!("unknown memory tool"),
        }
    }

    fn search(&self, args: Arguments) -> Result<Value> {
        ensure!(
            args.query.len() <= 4096 && args.query.split_whitespace().count() <= 128,
            "memory query too long"
        );
        ensure!(
            args.tags.as_ref().is_none_or(|v| v.len() <= 64),
            "too many memory tags"
        );
        let scopes = match args.scope.as_deref() {
            None | Some("all") => self.scopes(),
            Some(name) => vec![self.scope(name)?],
        };
        let results = search_where(
            &self.dir.join("memory"),
            Query {
                text: args.query,
                status: Some("active".into()),
                kind: args.kind,
                tags: args.tags.unwrap_or_default(),
                limit: Some(args.limit.unwrap_or(10).clamp(1, 50)),
                ..Default::default()
            },
            self.active,
            |entry| scopes.contains(&entry.scope.as_str()),
        )?;
        Ok(
            json!({"memories":results.entries.iter().map(agent_entry).collect::<Vec<_>>(),
                  "total": results.total, "scopes": scopes}),
        )
    }

    fn save<G>(&self, args: Arguments, before_write: impl FnOnce() -> Result<G>) -> Result<Value> {
        let text = args
            .text
            .as_deref()
            .map(markdown_text)
            .filter(|text| !text.is_empty())
            .context("memory text is required")?;
        let scopes = self.scopes();
        let (folder, _lock) = lock_store_while(self.dir, self.active)?;
        let previous = args
            .id
            .as_deref()
            .map(|id| read_in(&folder, id))
            .transpose()?;
        if let Some(entry) = &previous {
            ensure!(
                scopes.contains(&entry.scope.as_str()) && entry.status == "active",
                "memory is outside the active scopes"
            );
            ensure!(
                entry.origin == "agent",
                "edit this memory from the desktop or CLI"
            );
        }
        let kind = args
            .kind
            .as_deref()
            .or(previous.as_ref().map(|entry| entry.kind.as_str()))
            .unwrap_or("fact");
        let scope = match (args.scope.as_deref(), &previous) {
            (Some(scope), _) => self.scope(scope)?,
            (None, Some(entry)) => &entry.scope,
            (None, None) if matches!(kind, "profile" | "preference" | "rule") => "global",
            (None, None) => self.project.as_deref().unwrap_or("global"),
        };
        if previous.is_none() {
            let duplicate = search_where(
                &folder,
                Query {
                    status: Some("active".into()),
                    limit: Some(1),
                    ..Default::default()
                },
                self.active,
                |entry| entry.scope == scope && entry.kind == kind && entry.text == text,
            )?;
            if let Some(entry) = duplicate.entries.first() {
                return Ok(agent_entry(entry));
            }
        }
        let existing = previous
            .as_ref()
            .map(|entry| (entry.id.as_str(), entry.revision.as_str()));
        let _policy = before_write()?;
        let saved = save_locked(
            &folder,
            existing,
            Changes {
                text: Some(text),
                kind: Some(kind.into()),
                scope: Some(scope.into()),
                tags: args.tags,
                why: args.why,
                ..Default::default()
            },
            "agent",
            None,
        )?;
        Ok(agent_entry(&saved))
    }

    fn forget<G>(&self, id: &str, before_write: impl FnOnce() -> Result<G>) -> Result<Value> {
        let (folder, _lock) = lock_store_while(self.dir, self.active)?;
        let entry = read_in(&folder, id)?;
        ensure!(
            self.scopes().contains(&entry.scope.as_str()),
            "memory is outside the active scopes"
        );
        if entry.status != "archived" {
            ensure!(
                entry.status == "active",
                "memory is outside the active scopes"
            );
            let _policy = before_write()?;
            save_locked(
                &folder,
                Some((id, &entry.revision)),
                Changes {
                    status: Some("archived".into()),
                    ..Default::default()
                },
                "agent",
                None,
            )?;
        }
        Ok(json!({"id":id,"status":"archived"}))
    }
}

fn agent_entry(entry: &Entry) -> Value {
    json!({"id":entry.id,"text":entry.text,"kind":entry.kind,"scope":entry.scope,
           "tags":entry.tags,"why":entry.why,"pinned":entry.pinned})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdio_memory_obeys_project_and_agent_scopes() -> Result<()> {
        fn run(root: &Path, project: &str, messages: &[Value]) -> Result<Vec<Value>> {
            let input = messages
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            let mut output = Vec::new();
            serve(
                root,
                Some("codex"),
                Some(project),
                input.as_bytes(),
                &mut output,
            )?;
            String::from_utf8(output)?
                .lines()
                .map(|line| nextjson::from_str(line).map_err(anyhow::Error::msg))
                .collect()
        }
        fn call(id: i32, name: &str, arguments: Value) -> Value {
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}})
        }
        fn content(value: &Value) -> Value {
            let text = value
                .pointer("/result/content/0/text")
                .and_then(Value::as_str)
                .unwrap();
            nextjson::from_str(text).unwrap()
        }

        let home = tempfile::tempdir()?;
        let root = home.path();
        let response = run(
            root,
            "example/current",
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                call(
                    2,
                    "memory_save",
                    json!({"scope":"project","text":"Run the Windows tests."}),
                ),
                call(
                    3,
                    "memory_save",
                    json!({"scope":"project","text":"Run the Windows tests."}),
                ),
                call(4, "memory_search", json!({})),
            ],
        )?;
        assert_eq!(response.len(), 4);
        assert_eq!(
            response[0].pointer("/result/protocolVersion"),
            Some(&json!("2025-06-18"))
        );
        let created = content(&response[1]);
        let id = created.get("id").and_then(Value::as_str).unwrap();
        assert_eq!(content(&response[2]).get("id"), Some(&json!(id)));
        assert_eq!(content(&response[3]).get("total"), Some(&json!(1)));

        let other = run(
            root,
            "example/other",
            &[
                call(5, "memory_search", json!({})),
                call(6, "memory_forget", json!({"id":id})),
            ],
        )?;
        assert_eq!(content(&other[0]).get("total"), Some(&json!(0)));
        assert_eq!(other[1].pointer("/result/isError"), Some(&json!(true)));
        let archived = run(
            root,
            "example/current",
            &[
                call(7, "memory_forget", json!({"id":id})),
                call(8, "memory_search", json!({})),
            ],
        )?;
        assert_eq!(
            content(&archived[0]).get("status"),
            Some(&json!("archived"))
        );
        assert_eq!(content(&archived[1]).get("total"), Some(&json!(0)));
        assert_eq!(super::super::read(root, id)?.status, "archived");
        Ok(())
    }
}
