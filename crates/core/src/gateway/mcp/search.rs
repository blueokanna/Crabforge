//! Reduce the schema payload for clients without native MCP tool search.
//! Callers supply a catalog already filtered by key, server and project.
use nextjson::{Value, json};
use std::{cmp::Reverse, collections::VecDeque, fmt::Write, sync::Arc, time::Duration};
use tokio::time::Instant;

pub(super) struct Definition {
    pub server: String,
    pub spec: Value,
}

// Keep a compact index for search, without retaining the parsed schema trees
// or the upstream metadata. Key and session generations come from the pool.
pub(super) struct Tool {
    server: Box<str>,
    name: Box<str>,
    description: Box<str>,
    schema: Box<str>,
}

pub(super) type Index = Arc<[Tool]>;

pub(super) fn index(tools: &[Definition]) -> Index {
    tools
        .iter()
        .map(|t| {
            let desc = t
                .spec
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Tool {
                server: t.server.as_str().into(),
                name: t.spec["name"]
                    .as_str()
                    .expect("validated MCP tool name")
                    .into(),
                description: desc[..desc.floor_char_boundary(4096)].into(),
                schema: t.spec["inputSchema"].to_string().into(),
            }
        })
        .collect()
}

pub(super) type Generation = ([u8; 32], u64, u64);
pub(super) type Generations = Vec<Generation>;
struct Cached {
    generations: Generations,
    index: Index,
    bytes: usize,
    created: Instant,
}

#[derive(Default)]
pub(super) struct Cache(VecDeque<Cached>);

impl Cache {
    pub(super) fn prune(&mut self) {
        self.0
            .retain(|entry| entry.created.elapsed() < Duration::from_secs(30));
    }

    pub(super) fn get(&mut self, generations: &Generations) -> Option<Index> {
        self.prune();
        self.0
            .iter()
            .find(|entry| &entry.generations == generations)
            .map(|entry| entry.index.clone())
    }

    pub(super) fn store(&mut self, generations: Generations, index: Index) {
        const MAX: usize = 4 * 1024 * 1024;
        let bytes = index
            .iter()
            .map(|tool| {
                size_of::<Tool>()
                    + tool.name.len()
                    + tool.server.len()
                    + tool.description.len()
                    + tool.schema.len()
            })
            .sum::<usize>()
            + size_of_val(generations.as_slice());
        // A fresh listing of the same scoped servers supersedes its old
        // schemas even when every server has a new discovery generation.
        self.0.retain(|entry| {
            !entry
                .generations
                .iter()
                .map(|v| v.0)
                .eq(generations.iter().map(|v| v.0))
        });
        if bytes > MAX {
            return;
        }
        let mut used = self.0.iter().map(|v| v.bytes).sum::<usize>();
        while used + bytes > MAX || self.0.len() >= 32 {
            let Some(entry) = self.0.pop_front() else {
                break;
            };
            used -= entry.bytes;
        }
        self.0.push_back(Cached {
            generations,
            index,
            bytes,
            created: Instant::now(),
        });
    }
}

impl Tool {
    fn name(&self) -> &str {
        &self.name
    }

    fn local(&self) -> &str {
        self.name()
            .strip_prefix(self.server.as_ref())
            .and_then(|s| s.strip_prefix("__"))
            .unwrap_or(self.name())
    }

    fn description(&self) -> &str {
        &self.description
    }
}

impl Definition {
    fn always_loaded(&self) -> bool {
        self.spec.get("_meta").is_some_and(|meta| {
            ["anthropic/alwaysLoad", "antigravity/alwaysLoad"]
                .iter()
                .any(|k| meta.get(k).and_then(Value::as_bool) == Some(true))
        })
    }
}

pub(super) fn on_demand(agent: Option<&str>, query: Option<&str>) -> bool {
    if let Some(agent) = agent {
        let kind = agent.split(['/', '#', '@']).next().unwrap_or_default();
        return !matches!(
            kind,
            "claude"
                | "claude-desktop"
                | "codex"
                | "pi"
                | "droid"
                | "omp"
                | "fx"
                | "agy"
                | "antigravity"
        );
    }
    query.is_some_and(|q| {
        url::form_urlencoded::parse(q.as_bytes()).any(|(k, v)| k == "tools" && v == "on-demand")
    })
}

// Discovery sorts servers and preserves each server's tool order. Keep
// names whole and share the available space between visible servers.
fn append_names(text: &mut String, tools: &[Tool], filter: Option<&str>, limit: usize) {
    let groups = || {
        tools
            .chunk_by(|a, b| a.server == b.server)
            .filter(|group| filter.is_none_or(|s| group[0].server.eq_ignore_ascii_case(s)))
    };
    let count = groups().count();
    for (i, group) in groups().enumerate() {
        let server = &group[0].server;
        let remaining = limit.saturating_sub(text.len());
        let title = format!("\n{server} ({})", group.len());
        let reserve = if i + 1 < count { 24 } else { 0 };
        if remaining < title.len() + reserve {
            let tail = format!("\nand {} more servers", count - i);
            if tail.len() <= remaining {
                text.push_str(&tail);
            }
            break;
        }
        let share = (remaining / (count - i))
            .max(title.len() + 22)
            .min(remaining - reserve);
        let end = text.len() + share;
        text.push_str(&title);
        for (j, tool) in group.iter().enumerate() {
            let reserve = if j + 1 == group.len() { 0 } else { 16 };
            if text.len() + 2 + tool.local().len() + reserve > end {
                if j > 0 {
                    let _ = write!(text, ", +{}", group.len() - j);
                }
                break;
            }
            text.push_str(if j == 0 { "  " } else { ", " });
            text.push_str(tool.local());
        }
    }
}

pub(super) fn list(tools: Vec<Definition>, index: &[Tool]) -> Vec<Value> {
    let mut description = String::from(
        "Search available MCP tools by task or exact name. Optionally restrict the search to one server. An empty query lists every permitted name. Use call_tool with a returned name.",
    );
    append_names(&mut description, index, None, 1200);
    let mut visible = vec![
        json!({"name":"find_tools", "description":description,
            "inputSchema":{"type":"object","properties":{"query":{"type":"string","maxLength":256},"server":{"type":"string","maxLength":64}},"required":["query"]}}),
        json!({"name":"call_tool", "description":"Run one tool by its exact name from find_tools, with its arguments as a JSON object.",
            "inputSchema":{"type":"object","properties":{"name":{"type":"string"},"arguments":{"type":"object"}},"required":["name","arguments"]}}),
    ];
    visible.extend(
        tools
            .into_iter()
            .filter(Definition::always_loaded)
            .map(|t| t.spec),
    );
    visible
}

pub(super) fn unknown(tools: &[Tool], target: &str, complete: bool) -> String {
    let mut message = if complete {
        String::from(
            "Unknown or ambiguous tool name. Use find_tools to check the exact name and schema.",
        )
    } else {
        String::from(
            "Some servers are unavailable. Use an exact server__tool name returned by find_tools.",
        )
    };
    let target = target
        .rsplit("__")
        .next()
        .unwrap_or(target)
        .to_ascii_lowercase();
    let keys = words(&target)
        .filter(|s| s.len() > 1)
        .take(16)
        .collect::<Vec<_>>();
    let mut nearby = tools
        .iter()
        .filter_map(|tool| {
            let local = tool.local().to_ascii_lowercase();
            let score = words(&local).filter(|s| keys.contains(s)).count();
            (score > 0).then_some((Reverse(score), tool.name()))
        })
        .collect::<Vec<_>>();
    nearby.sort_unstable();
    for (i, (_, name)) in nearby.into_iter().take(5).enumerate() {
        message.push_str(if i == 0 {
            " Similar names include "
        } else {
            ", "
        });
        message.push_str(name);
    }
    message
}

// A literal name always wins. Only accept a client's prefix or a short name
// if it resolves to exactly one tool in this caller's catalog.
pub(super) fn resolve(tools: &[Tool], target: &str, complete: bool) -> Option<String> {
    if let Some(exact) = tools.iter().find(|t| t.name() == target) {
        return Some(exact.name().to_owned());
    }
    // A missing server may own a second tool with the same short name.
    if !complete {
        return None;
    }
    let normalized = target.to_ascii_lowercase();
    let mut matches = tools.iter().filter(|tool| {
        let full = tool.name().to_ascii_lowercase();
        let single = full.replacen("__", "_", 1);
        tool.local().eq_ignore_ascii_case(target)
            || [&full, &single].into_iter().any(|name| {
                normalized
                    .strip_suffix(name)
                    .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with("__"))
            })
    });
    let first = matches.next()?;
    matches.next().is_none().then(|| first.name().to_owned())
}

pub(super) fn call(mut params: Value) -> Option<(String, Value)> {
    let fields = params.as_object_mut()?;
    let Value::String(name) = fields.remove("name")? else {
        return None;
    };
    if name.is_empty() || name.len() > 512 {
        return None;
    }
    let mut args = fields.remove("arguments").unwrap_or_else(|| json!({}));
    if let Value::String(text) = args {
        args = nextjson::from_str(&text).ok()?;
    }
    args.is_object().then_some((name, args))
}

fn cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{20000}'..='\u{323af}')
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
}

fn stem(word: &str) -> &str {
    for suffix in ["ations", "ation", "ating", "ated", "ates", "ate"] {
        if let Some(root) = word.strip_suffix(suffix).filter(|root| root.len() >= 3) {
            return root;
        }
    }
    word
}

fn contains(text: &str, key: &str) -> bool {
    if !key.is_ascii() {
        if text.contains(key) {
            return true;
        }
        if !key.chars().all(cjk) {
            return false;
        }
        let mut pairs = 0;
        let mut hits = 0;
        for ((start, _), (end, c)) in key.char_indices().zip(key.char_indices().skip(1)) {
            pairs += 1;
            if text.contains(&key[start..end + c.len_utf8()]) {
                hits += 1;
            }
        }
        return pairs > 0 && hits * 2 >= pairs;
    }
    words(text).any(|word| {
        word == key
            || stem(word) == stem(key)
            || (key.len() >= 4 && word.starts_with(key))
            || (word.len() >= 4 && key.starts_with(word))
    })
}

pub(super) struct Query {
    raw: String,
    keys: Vec<String>,
    server: Option<String>,
}

impl Query {
    pub(super) fn parse(args: &Value) -> Option<Self> {
        let raw = args.get("query").map_or(Some(""), Value::as_str)?.trim();
        if raw.chars().count() > 256 {
            return None;
        }
        let server = match args.get("server") {
            None => None,
            Some(v) => Some(v.as_str()?.trim().to_owned()).filter(|s| !s.is_empty()),
        };
        if server.as_ref().is_some_and(|s| s.len() > 64) {
            return None;
        }
        let raw = raw.to_lowercase();
        let mut split = String::new();
        let mut previous = false;
        for c in raw.chars() {
            if previous != cjk(c) {
                split.push(' ');
            }
            previous = cjk(c);
            split.push(if "帮我请个的了".contains(c) {
                ' '
            } else {
                c
            });
        }
        let mut keys = Vec::new();
        for word in words(&split) {
            if word.len() > 1
                && !matches!(
                    word,
                    "an" | "the"
                        | "to"
                        | "my"
                        | "of"
                        | "for"
                        | "in"
                        | "on"
                        | "and"
                        | "with"
                        | "please"
                )
                && !keys.iter().any(|s| s == word)
            {
                keys.push(word.to_owned());
            }
        }
        Some(Self { raw, keys, server })
    }

    fn score(&self, tool: &Tool) -> Option<usize> {
        if tool.name().eq_ignore_ascii_case(&self.raw)
            || tool.local().eq_ignore_ascii_case(&self.raw)
        {
            return Some(usize::MAX);
        }
        let name = tool.name().to_ascii_lowercase();
        let local = &name[name.len() - tool.local().len()..];
        let description = tool.description().to_lowercase();
        let (mut total, mut hits, mut score, mut named) = (0, 0, 0, false);
        for key in &self.keys {
            if !key.is_ascii() && description.is_ascii() {
                continue;
            }
            total += 1;
            if contains(&name, key) {
                named = true;
                hits += 1;
                score += 3 + usize::from(contains(local, key));
            } else if contains(&description, key) {
                hits += 1;
                score += 1;
            }
        }
        (hits > 0 && hits * 3 >= total * 2 && (named || hits == total)).then_some(score)
    }

    pub(super) fn find(&self, tools: &[Tool], complete: bool) -> Value {
        let candidates = tools.iter().filter(|t| {
            self.server
                .as_deref()
                .is_none_or(|s| s.eq_ignore_ascii_case(&t.server))
        });
        let mut text = String::new();
        if self.raw.is_empty() {
            for tool in candidates {
                let _ = writeln!(text, "{}", tool.name());
            }
        } else {
            let mut ranked = candidates
                .filter_map(|t| self.score(t).map(|score| (Reverse(score), t)))
                .collect::<Vec<_>>();
            ranked.sort_unstable_by(|(sa, a), (sb, b)| {
                sa.cmp(sb).then_with(|| a.name().cmp(b.name()))
            });
            for (i, (_, t)) in ranked.into_iter().take(20).enumerate() {
                let _ = writeln!(text, "{}", t.name());
                let desc = t.description();
                if i < 5 {
                    let _ = writeln!(
                        text,
                        "{}\n{}",
                        &desc[..desc.floor_char_boundary(4096)],
                        t.schema
                    );
                } else {
                    let clause = desc
                        .split(['\n', '。', '；', ';'])
                        .next()
                        .unwrap_or_default();
                    let end = clause
                        .char_indices()
                        .nth(120)
                        .map_or(clause.len(), |(offset, _)| offset);
                    let _ = writeln!(text, "{}", &clause[..end]);
                }
            }
        }
        if text.is_empty() {
            text.push_str(
                "No matching tool. Check the intended action before calling a similarly named tool. Use an empty query to list available names.",
            );
            if !self.raw.is_ascii() && tools.iter().all(|t| t.description().is_ascii()) {
                text.push_str(" Try English keywords.");
            }
            append_names(&mut text, tools, self.server.as_deref(), 1900);
        }
        if !complete {
            text.push_str("\nSome servers are unavailable. Only complete listings are shown.");
        }
        json!({"content":[{"type":"text","text":text}]})
    }
}
