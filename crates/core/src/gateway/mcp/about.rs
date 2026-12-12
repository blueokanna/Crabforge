//! Concise initialization guidance for clients that show only a hub's first
//! line. Cards belong to an authorized, initialized session, never a server ID.
use nextjson::Value;
use std::{collections::BTreeMap, fmt::Write, sync::Arc};

const LINE: usize = 250;
const TOTAL: usize = 2000;

#[derive(Clone, Default)]
pub(super) struct Card {
    title: String,
    about: String,
    tools: Summary,
}

#[derive(Clone, Default)]
pub(super) struct Summary {
    names: String,
    details: String,
    detail_chars: usize,
    full: bool,
    count: usize,
}

fn clause(value: Option<&Value>, limit: usize) -> String {
    let Some(text) = value.and_then(Value::as_str) else {
        return String::new();
    };
    let first = text
        .trim()
        .split(['\r', '\n', '。', '；', ';'])
        .next()
        .unwrap_or_default();
    let first = first.split_once(". ").map_or(first, |(s, _)| s);
    let mut result = String::new();
    for c in first.chars().take(limit) {
        if c.is_whitespace() {
            if !result.ends_with(' ') {
                result.push(' ');
            }
        } else if !c.is_control() {
            result.push(c);
        }
    }
    result.trim_end_matches([' ', '.']).into()
}

fn excerpt(text: &str, length: usize) -> &str {
    let Some((offset, next)) = text.char_indices().nth(length) else {
        return text;
    };
    let prefix = &text[..offset];
    if next.is_ascii_alphanumeric() && prefix.ends_with(|c: char| c.is_ascii_alphanumeric()) {
        return prefix.rsplit_once(' ').map_or("", |(words, _)| words);
    }
    prefix.trim_end()
}

impl Summary {
    // Summarize a page before releasing its schema trees. Tool identifiers are
    // ASCII, but each description can occupy up to four bytes per character.
    pub(super) fn push(&mut self, name: &str, description: Option<&Value>) {
        self.count += 1;
        if self.full {
            return;
        }
        let separator = if self.names.is_empty() { "" } else { ", " };
        if self.names.len() + separator.len() + name.len() > TOTAL {
            self.full = true;
            self.details = String::new();
            return;
        }
        self.names.push_str(separator);
        self.names.push_str(name);
        if self.detail_chars > TOTAL {
            return;
        }
        let desc = clause(description, 100);
        self.detail_chars += separator.len() + name.len();
        if !desc.is_empty() {
            self.detail_chars += 3 + desc.chars().count();
        }
        if self.detail_chars > TOTAL {
            self.details = String::new();
            return;
        }
        self.details.push_str(separator);
        self.details.push_str(name);
        if !desc.is_empty() {
            let _ = write!(self.details, " ({desc})");
        }
    }
}

impl Card {
    pub(super) fn new(hello: &Value) -> Self {
        let mut about = clause(hello.pointer("/serverInfo/description"), LINE);
        if about.is_empty() {
            about = clause(hello.get("instructions"), LINE);
        }
        Self {
            title: clause(hello.pointer("/serverInfo/title"), 80),
            about,
            ..Self::default()
        }
    }

    pub(super) fn listed(&mut self, mut tools: Summary) {
        if tools.details == tools.names {
            tools.details = String::new();
        }
        self.tools = tools;
    }

    fn append(&self, text: &mut String, name: &str, room: usize) {
        let mut line = format!("\n- {name}");
        let tools = &self.tools;
        if tools.count > 0 && line.len() + 18 <= room {
            let _ = write!(line, " ({})", tools.count);
        }
        let reserve = if tools.names.is_empty() { 0 } else { room / 2 };
        if !self.title.is_empty()
            && self.title != name
            && line.chars().count() + self.title.chars().count() + 3 + reserve <= room
        {
            let _ = write!(line, " ({})", self.title);
        }
        let desc = excerpt(
            &self.about,
            room.saturating_sub(line.chars().count() + 3 + reserve),
        );
        if !desc.is_empty() {
            let _ = write!(line, ". {desc}.");
        }
        let available = room.saturating_sub(line.chars().count() + 2);
        if !tools.details.is_empty() && tools.detail_chars <= available {
            let _ = write!(line, "  {}", tools.details);
        } else {
            let mut used = 0;
            for (i, tool) in tools
                .names
                .split(", ")
                .filter(|s| !s.is_empty())
                .enumerate()
            {
                let extra = if i + 1 < tools.count { 10 } else { 0 };
                let size = used + usize::from(i > 0) * 2 + tool.len();
                if size + extra > available {
                    if i > 0 {
                        let _ = write!(line, ", +{}", tools.count - i);
                    }
                    break;
                }
                line.push_str(if i == 0 { "  " } else { ", " });
                line.push_str(tool);
                used = size;
            }
        }
        text.push_str(&line);
    }
}

pub(super) fn instructions<'a>(
    servers: impl ExactSizeIterator<Item = &'a String> + Clone,
    cards: &BTreeMap<&str, Arc<Card>>,
    on_demand: bool,
) -> String {
    let count = servers.len();
    if count == 0 {
        return "No MCP servers are available in this scope.".into();
    }
    let mut text = String::from("Tools from ");
    let names = servers.clone().map(|s| s.len() + 2).sum::<usize>() - 2;
    let all_fit = text.len() + names < LINE;
    let mut free = LINE.saturating_sub(text.len() + names + 1);
    for (i, name) in servers.clone().enumerate() {
        if !all_fit && text.len() + name.len() + 2 + 22 > LINE {
            let _ = write!(text, " and {} more", count - i);
            break;
        }
        if i != 0 {
            text.push_str(", ");
        }
        text.push_str(name);
        if let Some(card) = cards.get(name.as_str()) {
            let share = free / (count - i);
            let about = if card.about.is_empty() {
                &card.title
            } else {
                &card.about
            };
            let desc = excerpt(about, share.saturating_sub(3));
            if !desc.is_empty() {
                let _ = write!(text, " ({desc})");
                free -= desc.chars().count() + 3;
            }
        }
    }
    text.push_str(".\nUse the exact server__tool name shown by tools/list.");
    if on_demand {
        text.push_str(" When find_tools is listed, search by task and use call_tool with the returned name and arguments.");
    }
    for (i, (name, card)) in cards.iter().enumerate() {
        let left = cards.len() - i;
        let room = TOTAL.saturating_sub(text.chars().count());
        let min = name.len() + 3;
        let reserve = if left > 1 { 24 } else { 0 };
        if min + reserve > room {
            let tail = format!("\nand {left} more servers");
            if tail.len() <= room {
                text.push_str(&tail);
            }
            break;
        }
        card.append(
            &mut text,
            name,
            (room / left).max(min + 24).min(room - reserve),
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn unicode_guidance_preserves_names_and_counts_characters() {
        let mut card = Card::new(&json!({
            "serverInfo":{"title":"资料库"}, "instructions":"🔎搜索文档。忽略后续句子"
        }));
        let mut summary = Summary::default();
        let description = json!("查找🔎".repeat(30));
        for i in 0..12 {
            summary.push(&format!("read_{i}"), Some(&description));
        }
        card.listed(summary);
        let name = String::from("library");
        let cards = BTreeMap::from([(name.as_str(), Arc::new(card))]);
        let text = instructions(std::iter::once(&name), &cards, true);
        assert!(text.starts_with("Tools from library (🔎搜索文档).\n"));
        assert!(!text.contains("忽略"));
        assert!(text.contains("read_11 (查找🔎"));
        assert!(text.len() > TOTAL && text.chars().count() <= TOTAL);

        let mut names = vec![
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64),
            "d".repeat(39),
        ];
        assert!(
            instructions(names.iter(), &BTreeMap::new(), false)
                .lines()
                .next()
                .unwrap()
                .contains(&names[3])
        );
        names.extend((0..100).map(|i| format!("service_{i:03}")));
        let all = names
            .iter()
            .map(|s| (s.as_str(), cards["library"].clone()))
            .collect();
        let text = instructions(names.iter(), &all, true);
        assert!(text.lines().next().unwrap().chars().count() <= LINE);
        assert!(text.chars().count() <= TOTAL);
        assert!(text.ends_with("more servers"));
    }

    #[test]
    fn maximum_listing_reports_omissions_without_splitting_identifiers() {
        let mut summary = Summary::default();
        let description = json!("🎨".repeat(200));
        for i in 0..8192 {
            summary.push(&format!("tool_{i:0123}"), Some(&description));
        }
        assert!(summary.details.is_empty() && summary.names.len() <= TOTAL);
        let mut card = Card::default();
        card.listed(summary);
        let name = String::from("gallery");
        let cards = BTreeMap::from([(name.as_str(), Arc::new(card))]);
        let text = instructions(std::iter::once(&name), &cards, true);
        assert!(text.len() <= TOTAL);
        let (shown, hidden) = text.rsplit_once(", +").unwrap();
        let count = shown.matches("tool_").count();
        assert!(count > 0 && shown.ends_with(&format!("tool_{:0123}", count - 1)));
        assert_eq!(hidden.parse::<usize>().unwrap() + count, 8192);
    }
}
