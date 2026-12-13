use anyhow::{Context, Result, ensure};
use nextjson::{
    Value,
    formats::{Format, Json5},
    json,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
};

const MAX_DEPTH: usize = 64;

pub(crate) struct Object {
    members: Vec<Member>,
    close: usize,
}

struct Member {
    key: String,
    start: usize,
    value: Range<usize>,
    comma: Option<usize>,
}

pub(crate) struct Array {
    elements: Vec<(Range<usize>, Option<usize>)>,
    close: usize,
}

struct Cursor<'a> {
    source: &'a str,
    index: usize,
    check_nested_keys: bool,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.index).copied()
    }

    fn consume(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, byte: u8) -> Result<()> {
        ensure!(
            self.consume(byte),
            "expected {} in JSON configuration near byte {}",
            char::from(byte),
            self.index
        );
        Ok(())
    }

    fn skip(&mut self) -> Result<()> {
        loop {
            let rest = &self.source[self.index..];
            if let Some(comment) = rest.strip_prefix("//") {
                self.index += 2 + comment.find(['\r', '\n']).unwrap_or(comment.len());
            } else if let Some(comment) = rest.strip_prefix("/*") {
                self.index += 4 + comment.find("*/").context("unclosed JSON comment")?;
            } else {
                let spaces = rest.len() - rest.trim_start().len();
                if spaces == 0 {
                    return Ok(());
                }
                self.index += spaces;
            }
        }
    }

    fn string(&mut self, quote: u8) -> Result<()> {
        self.index += 1;
        while let Some(byte) = self.peek() {
            self.index += 1;
            if byte == quote {
                return Ok(());
            }
            if byte == b'\\' && self.peek().is_some() {
                self.index += 1;
            }
        }
        anyhow::bail!("unclosed JSON string")
    }

    fn atom(&mut self) -> Result<()> {
        let start = self.index;
        self.index += self.source[start..]
            .find(|ch: char| ch.is_whitespace() || ":,]}/".contains(ch))
            .unwrap_or(self.source.len() - start);
        ensure!(self.index > start, "missing JSON value");
        Ok(())
    }

    fn key(&mut self) -> Result<String> {
        let start = self.index;
        if let Some(quote @ (b'"' | b'\'')) = self.peek() {
            self.string(quote)?;
            let decoded: Value = Json5
                .decode(&self.source.as_bytes()[start..self.index])
                .map_err(anyhow::Error::msg)?;
            Ok(decoded
                .as_str()
                .context("expected JSON object key")?
                .to_owned())
        } else {
            self.atom()?;
            let property = &self.source[start..self.index];
            let decoded: Value = Json5
                .decode(format!("{{{property}:null}}").as_bytes())
                .map_err(anyhow::Error::msg)?;
            let (key, _) = decoded
                .as_object()
                .and_then(|object| object.iter().next())
                .context("invalid JSON object key")?;
            Ok(key.to_owned())
        }
    }

    fn value(&mut self, depth: usize) -> Result<()> {
        ensure!(
            depth <= MAX_DEPTH,
            "JSON configuration has more than {MAX_DEPTH} nested levels"
        );
        match self.peek() {
            Some(b'{') => {
                self.object(depth, false)?;
                Ok(())
            }
            Some(b'[') => {
                self.array(depth, false)?;
                Ok(())
            }
            Some(quote @ (b'"' | b'\'')) => self.string(quote),
            _ => self.atom(),
        }
    }

    fn array(&mut self, depth: usize, collect: bool) -> Result<Array> {
        self.expect(b'[')?;
        self.skip()?;
        let mut elements = Vec::new();
        while self.peek() != Some(b']') {
            let start = self.index;
            self.value(depth + 1)?;
            let end = self.index;
            self.skip()?;
            let comma = self.peek().filter(|&byte| byte == b',').map(|_| self.index);
            if collect {
                elements.push((start..end, comma));
            }
            if comma.is_none() {
                break;
            }
            self.index += 1;
            self.skip()?;
        }
        let close = self.index;
        self.expect(b']')?;
        Ok(Array { elements, close })
    }

    fn object(&mut self, depth: usize, collect: bool) -> Result<Object> {
        self.expect(b'{')?;
        self.skip()?;
        let mut members: Vec<Member> = Vec::new();
        let mut keys = HashSet::new();
        while self.peek() != Some(b'}') {
            let start = self.index;
            let key = self.key()?;
            self.skip()?;
            self.expect(b':')?;
            self.skip()?;
            let value_start = self.index;
            self.value(depth + 1)?;
            let value = value_start..self.index;
            self.skip()?;
            let comma = self.peek().filter(|&byte| byte == b',').map(|_| self.index);
            if collect {
                ensure!(
                    keys.insert(key.clone()),
                    "duplicate JSON configuration key {key:?}"
                );
                members.push(Member {
                    key,
                    start,
                    value,
                    comma,
                });
            } else if self.check_nested_keys {
                ensure!(keys.insert(key), "duplicate JSON configuration key");
            }
            if comma.is_none() {
                break;
            }
            self.index += 1;
            self.skip()?;
        }
        let close = self.index;
        self.expect(b'}')?;
        Ok(Object { members, close })
    }
}

// A picker relies on nested credentials, addresses and menu rows, including
// objects in arrays. Validate every key before JSON5 collapses duplicates.
pub(crate) fn unique_document(source: &str) -> Result<Value> {
    let source = source.trim_start_matches('\u{feff}');
    let mut cursor = Cursor {
        source,
        index: 0,
        check_nested_keys: true,
    };
    cursor.skip()?;
    cursor.object(0, false)?;
    cursor.skip()?;
    ensure!(
        cursor.index == source.len(),
        "unexpected content after JSON configuration object"
    );
    Json5.decode(source.as_bytes()).map_err(anyhow::Error::msg)
}

pub(crate) fn parse(source: &str, path: &[&str]) -> Result<Option<Object>> {
    let mut cursor = Cursor {
        source,
        check_nested_keys: false,
        index: if source.starts_with('\u{feff}') { 3 } else { 0 },
    };
    cursor.skip()?;
    let mut object = cursor.object(0, true)?;
    cursor.skip()?;
    ensure!(
        cursor.index == source.len(),
        "unexpected content after JSON configuration object"
    );
    for key in path {
        let Some(member) = object
            .members
            .iter()
            .find(|candidate| candidate.key == *key)
        else {
            return Ok(None);
        };
        cursor.index = member.value.start;
        object = cursor
            .object(0, true)
            .with_context(|| format!("expected {key} to contain an object"))?;
    }
    Ok(Some(object))
}

pub(crate) fn set(source: &str, path: &[&str], key: &str, value: Value) -> Result<String> {
    if let Some(object) = parse(source, path)? {
        return object.edit(source, key, Some(&value));
    }
    let mut value = json!({(key): value});
    for (index, key) in path.iter().enumerate().rev() {
        if let Some(parent) = parse(source, &path[..index])? {
            return parent.edit(source, key, Some(&value));
        }
        value = json!({(*key): value});
    }
    anyhow::bail!("missing JSON configuration object")
}

/// Update a managed object in one pass. Preserve trivia around retained entries
/// and descend only into changed objects, including annotated model limits.
pub(crate) fn sync_object(source: &str, path: &[&str], old: &Value, new: &Value) -> Result<String> {
    let (key, parent) = path.split_last().context("missing object path")?;
    let Some(object) = parse(source, parent)? else {
        return set(source, parent, key, new.clone());
    };
    let Some(member) = object.members.iter().find(|m| m.key == *key) else {
        return object.edit(source, key, Some(new));
    };
    let mut out = String::with_capacity(source.len());
    out.push_str(&source[..member.value.start]);
    sync_value(&source[member.value.clone()], old, new, &mut out)?;
    out.push_str(&source[member.value.end..]);
    Ok(out)
}

pub(crate) fn sync_document(source: &str, old: &Value, new: &Value) -> Result<String> {
    let mut cursor = Cursor {
        source,
        check_nested_keys: false,
        index: if source.starts_with('\u{feff}') { 3 } else { 0 },
    };
    cursor.skip()?;
    let start = cursor.index;
    cursor.value(0)?;
    let mut out = String::with_capacity(source.len());
    out.push_str(&source[..start]);
    sync_value(&source[start..cursor.index], old, new, &mut out)?;
    out.push_str(&source[cursor.index..]);
    Ok(out)
}

fn sync_value(source: &str, old: &Value, new: &Value, out: &mut String) -> Result<()> {
    if old == new {
        out.push_str(source);
        return Ok(());
    }
    if let (Some(before), Some(after)) = (old.as_array(), new.as_array()) {
        let array = Cursor {
            source,
            index: 0,
            check_nested_keys: false,
        }
        .array(0, true)?;
        ensure!(array.elements.len() == before.len(), "JSON array changed");
        if let Some(key) = ["model", "id"].into_iter().find(|key| {
            before
                .iter()
                .chain(after)
                .all(|row| row.get(key).is_some_and(Value::is_string))
        }) {
            return array.sync_rows(source, before, after, key, out);
        }
        let mut start = 0;
        for (index, (element, comma)) in array.elements.into_iter().enumerate() {
            out.push_str(&source[start..element.start]);
            if let Some(value) = after.get(index) {
                sync_value(&source[element.clone()], &before[index], value, out)?;
                if index + 1 < after.len() {
                    out.push(',');
                }
            }
            start = element.end;
            if let Some(comma) = comma {
                out.push_str(&source[start..comma]);
                start = comma + 1;
            }
        }
        out.push_str(&source[start..array.close]);
        for (index, value) in after.iter().enumerate().skip(before.len()) {
            out.push_str(&Object::encode(value)?);
            if index + 1 < after.len() {
                out.push(',');
            }
        }
        out.push(']');
        return Ok(());
    }
    let (Some(before), Some(after)) = (old.as_object(), new.as_object()) else {
        out.push_str(&Object::encode(new)?);
        return Ok(());
    };
    let object = Cursor {
        source,
        index: 0,
        check_nested_keys: false,
    }
    .object(0, true)?;
    let mut start = 0;
    let mut remaining = after.len();
    for member in object.members {
        out.push_str(&source[start..member.start]);
        if let Some(value) = after.get(&member.key) {
            out.push_str(&source[member.start..member.value.start]);
            let previous = before
                .get(&member.key)
                .context("JSON configuration changed")?;
            sync_value(&source[member.value.clone()], previous, value, out)?;
            remaining -= 1;
            if remaining > 0 {
                out.push(',');
            }
        }
        start = member.value.end;
        if let Some(comma) = member.comma {
            out.push_str(&source[start..comma]);
            start = comma + 1;
        }
    }
    out.push_str(&source[start..object.close]);
    for (key, value) in after.iter().filter(|(key, _)| !before.contains_key(key)) {
        out.push_str(&Object::encode(&Value::from(key))?);
        out.push(':');
        out.push_str(&Object::encode(value)?);
        remaining -= 1;
        if remaining > 0 {
            out.push(',');
        }
    }
    ensure!(remaining == 0, "JSON object changed");
    out.push('}');
    Ok(())
}

impl Object {
    pub(crate) fn keys(&self) -> impl Iterator<Item = &str> {
        self.members.iter().map(|member| member.key.as_str())
    }

    pub(crate) fn array(&self, source: &str, key: &str) -> Result<Option<Array>> {
        self.members
            .iter()
            .find(|member| member.key == key)
            .map(|member| {
                Cursor {
                    source,
                    index: member.value.start,
                    check_nested_keys: false,
                }
                .array(0, true)
            })
            .transpose()
            .with_context(|| format!("expected {key} to contain an array"))
    }
    pub(crate) fn entries(self, source: &str) -> impl Iterator<Item = (String, &str)> {
        self.members
            .into_iter()
            .map(|member| (member.key, &source[member.value]))
    }

    pub(crate) fn value<'a>(&self, source: &'a str, key: &str) -> Option<&'a str> {
        self.members
            .iter()
            .find(|member| member.key == key)
            .map(|member| &source[member.value.clone()])
    }

    fn encode(value: &Value) -> Result<String> {
        nextjson::to_string(value).map_err(anyhow::Error::msg)
    }

    pub(crate) fn edit(
        self,
        source: &str,
        key: &str,
        replacement: Option<&Value>,
    ) -> Result<String> {
        let mut text = source.to_owned();
        let position = self.members.iter().position(|member| member.key == key);
        match (position, replacement) {
            (Some(index), Some(value)) => {
                text.replace_range(self.members[index].value.clone(), &Self::encode(value)?);
            }
            (Some(index), None) => {
                let member = &self.members[index];
                if let Some(comma) = member.comma {
                    text.remove(comma);
                    text.replace_range(member.start..member.value.end, "");
                } else {
                    text.replace_range(member.start..member.value.end, "");
                    if index > 0 {
                        text.remove(
                            self.members[index - 1]
                                .comma
                                .context("missing object separator")?,
                        );
                    }
                }
            }
            (None, Some(value)) => {
                let key = Self::encode(&Value::from(key))?;
                let end = self.close;
                let line = &source[source[..end].rfind('\n').map_or(0, |at| at + 1)..end];
                let newline = if source.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                let indentation = if line.trim().is_empty() { line } else { "" };
                let addition = format!("  {key}: {}{newline}{indentation}", Self::encode(value)?);
                if line.trim().is_empty() {
                    text.insert_str(end, &addition);
                } else {
                    text.insert_str(end, &format!("{newline}{addition}"));
                }
                if let Some(last) = self.members.last().filter(|last| last.comma.is_none()) {
                    text.insert(last.value.end, ',');
                }
            }
            (None, None) => {}
        }
        Ok(text)
    }
}

impl Array {
    // Keep leading annotations and nested comments with their model when a
    // profile changes order. Legacy providers can share IDs across env keys.
    fn sync_rows(
        &self,
        source: &str,
        before: &[Value],
        after: &[Value],
        key: &str,
        out: &mut String,
    ) -> Result<()> {
        fn identity<'a>(row: &'a Value, key: &str) -> (&'a str, Option<&'a str>) {
            (
                row[key].as_str().expect("validated model identifier"),
                row.get("envKey").and_then(Value::as_str),
            )
        }
        let mut rows = HashMap::with_capacity(before.len());
        let mut start = 1;
        for ((span, comma), row) in self.elements.iter().zip(before) {
            let end = comma.unwrap_or(span.end);
            let parts = (
                &source[start..span.start],
                &source[span.clone()],
                &source[span.end..end],
                row,
            );
            rows.entry(identity(row, key))
                .or_insert_with(VecDeque::new)
                .push_back(parts);
            start = comma.map_or(end, |at| at + 1);
        }
        out.push('[');
        for (index, row) in after.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            if let Some((prefix, text, suffix, old)) = rows
                .get_mut(&identity(row, key))
                .and_then(VecDeque::pop_front)
            {
                out.push_str(prefix);
                sync_value(text, old, row, out)?;
                out.push_str(suffix);
            } else {
                out.push_str(&Object::encode(row)?);
            }
        }
        out.push_str(&source[start..]);
        Ok(())
    }

    pub(crate) fn values<'a>(&'a self, source: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.elements
            .iter()
            .map(move |(range, _)| &source[range.clone()])
    }

    pub(crate) fn append(self, source: &str, replacement: &Value) -> Result<String> {
        let encoded = Object::encode(replacement)?;
        let mut text = source.to_owned();
        text.insert_str(self.close, &encoded);
        if let Some((last, None)) = self.elements.last() {
            text.insert(last.end, ',');
        }
        Ok(text)
    }

    pub(crate) fn remove(self, source: &str, index: usize) -> Result<String> {
        let (element, comma) = self.elements.get(index).context("hook entry moved")?;
        let mut text = source.to_owned();
        if let Some(comma) = comma {
            text.remove(*comma);
        }
        text.replace_range(element.clone(), "");
        if comma.is_none() && index > 0 {
            text.remove(
                self.elements[index - 1]
                    .1
                    .context("missing array separator")?,
            );
        }
        Ok(text)
    }

    pub(crate) fn replace(self, source: &str, index: usize, value: &str) -> Result<String> {
        let (range, _) = self.elements.get(index).context("hook entry moved")?;
        let mut text = source.to_owned();
        text.replace_range(range.clone(), value);
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_comments_follow_retained_entries_across_profile_changes() -> Result<()> {
        let source = r#"{"models":[/* old */{"id":"gone"},/* first */{"id":"m","envKey":"a","value": 2 /* note */},/* second */{"id":"m","envKey":"b"},]}"#;
        let old: Value = Json5
            .decode(source.as_bytes())
            .map_err(anyhow::Error::msg)?;
        let next = json!({"models":[{"id":"m","envKey":"b"},{"id":"added"},{"id":"m","envKey":"a","value":3}]});
        let text = sync_document(source, &old, &next)?;
        assert!(text.contains(r#"/* second */{"id":"m","envKey":"b"}"#));
        assert!(text.contains(r#"/* first */{"id":"m","envKey":"a","value": 3 /* note */}"#));
        let parsed: Value = Json5.decode(text.as_bytes()).map_err(anyhow::Error::msg)?;
        assert_eq!(parsed, next);
        Ok(())
    }

    #[test]
    fn large_catalog_edits_keep_strict_json_and_nested_comments() -> Result<()> {
        let rows = |start: usize, end: usize, window: u32| {
            let entries: nextjson::Map = (start..end)
                .map(|i| {
                    (
                        format!("p/{i}"),
                        json!({"limit":{"context":window,"output":2048}}),
                    )
                })
                .collect();
            Value::from(entries)
        };
        let first = rows(0, 4000, 16000);
        let second = rows(1500, 5000, 20000);
        let source = json!({"models":first,"preserved":[1,2,3]}).to_string();
        let output = sync_object(&source, &["models"], &first, &second)?;
        let decoded: Value = nextjson::from_str(&output).map_err(anyhow::Error::msg)?;
        assert_eq!(decoded["models"], second);
        assert_eq!(decoded["preserved"], json!([1, 2, 3]));
        let empty = sync_object(&output, &["models"], &second, &json!({}))?;
        assert_eq!(
            nextjson::from_str::<Value>(&empty).unwrap()["models"],
            json!({})
        );
        let source = r#"{"models":{"a":1,"b":{"limit":{"context":2 /* 中文 */, "output":3}},"c":4,"d":5},"other":true}"#;
        let old: Value = Json5
            .decode(source.as_bytes())
            .map_err(anyhow::Error::msg)?;
        let new = json!({"b":{"limit":{"context":10,"extra":1}},"e":2,"f":3});
        let updated = sync_object(source, &["models"], &old["models"], &new)?;
        assert!(updated.contains("/* 中文 */"));
        let parsed: Value = Json5
            .decode(updated.as_bytes())
            .map_err(anyhow::Error::msg)?;
        assert_eq!(parsed, json!({"models":new,"other":true}));
        Ok(())
    }
}
