//! Scoped changes to native configuration files. NextJSON owns TOML syntax and
//! values. Keep the original spelling of anything outside the edited fields.
use anyhow::{Context, Result, ensure};
use nextjson::{
    Map, Value,
    formats::{Format, Toml},
    json,
};
use std::collections::BTreeMap;

fn decode(text: &str) -> Result<Map> {
    Toml.decode(text.as_bytes()).map_err(anyhow::Error::msg)
}

pub fn parse(text: &str) -> Result<Map> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    decode(text).or_else(|error| {
        // 0.1.6 can reject consecutive comment lines. Only omit comments
        // between complete statements, never lines inside a multiline string.
        if !text.lines().any(|line| line.trim_start().starts_with('#')) {
            return Err(error);
        }
        let mut input = String::new();
        for raw in statements(text) {
            let raw = raw?;
            if !raw.trim_start().starts_with('#') {
                input.push_str(raw);
            }
        }
        decode(&input)
    })
}

pub fn table<'a>(parent: &'a mut Map, key: &str) -> Result<&'a mut Map> {
    if !parent.contains_key(key) {
        parent.insert(key.into(), json!({}));
    }
    parent
        .get_mut(key)
        .and_then(Value::as_object_mut)
        .with_context(|| format!("expected TOML table {key:?}"))
}

fn encode(map: &Map) -> Result<String> {
    Ok(
        String::from_utf8(Toml.encode(map).map_err(anyhow::Error::msg)?)?
            .replace('\u{7f}', "\\u007F"),
    )
}

fn key(name: &str) -> Result<String> {
    let encoded = encode(&Map::from_iter([(name, false)]))?;
    Ok(encoded
        .strip_suffix(" = false\n")
        .context("invalid TOML key")?
        .to_owned())
}

// A scalar in a mixed array stays inline, even for an empty array (which
// NextJSON otherwise emits as zero array-of-table sections).
fn literal(value: &Value) -> Result<String> {
    let encoded = encode(&Map::from_iter([("v", json!([false, value]))]))?;
    let raw = encoded
        .strip_prefix("v = [false, ")
        .and_then(|s| s.strip_suffix("]\n"))
        .context("could not encode TOML field")?;
    if value.as_object().is_some_and(|map| !map.is_empty()) {
        let fields = raw
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .context("invalid inline TOML table")?;
        return Ok(format!("{{ {fields} }}"));
    }
    Ok(raw.to_owned())
}

/// A single block of assignments, with nested values kept inline.
pub(crate) fn fields(map: &Map) -> Result<String> {
    let text = if map
        .values()
        .any(|v| v.is_object() || v.as_array().is_some_and(|a| a.iter().all(Value::is_object)))
    {
        let mut text = String::new();
        for (name, value) in map.iter() {
            text.push_str(&format!("{} = {}\n", key(name)?, literal(value)?));
        }
        text
    } else {
        encode(map)?
    };
    ensure!(same(&decode(&text)?, map), "TOML fields did not round-trip");
    Ok(text)
}

// Use complete NextJSON documents as boundaries. In particular a header-like
// line in a multiline prompt must never start a new editable scope.
pub(crate) fn statements(mut text: &str) -> impl Iterator<Item = Result<&str>> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let mut end = 0;
        for line in text.split_inclusive('\n') {
            end += line.len();
            if end != line.len()
                && !line.contains(']')
                && !line.contains("\"\"\"")
                && !line.contains("'''")
            {
                continue;
            }
            let raw = &text[..end];
            if decode(raw).is_ok() {
                text = &text[end..];
                return Some(Ok(raw));
            }
        }
        text = "";
        Some(Err(anyhow::anyhow!("cannot isolate TOML statement")))
    })
}

pub(crate) fn header(raw: &str) -> Result<Vec<String>> {
    let map = decode(raw)?;
    let mut path = Vec::new();
    let mut current = &map;
    while let Some((name, value)) = current.iter().next() {
        path.push(name.to_owned());
        let Some(child) = value.as_object() else {
            break;
        };
        current = child;
    }
    Ok(path)
}

fn assignment(raw: &str) -> Result<(Vec<String>, usize)> {
    raw.match_indices('=')
        .find_map(|(index, _)| {
            let path = header(&format!("[{}]", &raw[..index])).ok()?;
            Some((path, raw.len() - raw[index + 1..].trim_start().len()))
        })
        .context("cannot locate TOML assignment")
}

fn at_mut<'a>(map: &'a mut Map, path: &[String]) -> Option<&'a mut Map> {
    path.iter()
        .try_fold(map, |parent, k| parent.get_mut(k)?.as_object_mut())
}

fn same(a: &Map, b: &Map) -> bool {
    // NextJSON Map equality includes insertion order. TOML groups keys before tables.
    a.len() == b.len()
        && a.iter().all(|(name, value)| {
            b.get(name)
                .is_some_and(|other| crate::json::equivalent(value, other))
        })
}

fn replace(raw: &str, start: usize, next: &Value) -> Result<String> {
    let end = raw
        .match_indices('#')
        .map(|(i, _)| i)
        .filter(|i| *i >= start)
        .find(|&i| decode(&raw[..i]).is_ok())
        .unwrap_or(raw.len());
    let end = raw[..end].trim_end().len();
    let original = &raw[start..end];
    let updated = if original.starts_with('{') && next.is_object() {
        inline_table(original, next.as_object().unwrap())?
    } else {
        literal(next)?
    };
    Ok(format!("{}{updated}{}", &raw[..start], &raw[end..]))
}

fn inline_table(raw: &str, next: &Map) -> Result<String> {
    let mut pending = next.clone();
    let mut rest = &raw[1..raw.len() - 1];
    let mut entries = Vec::new();
    while !rest.trim().is_empty() {
        let (end, old) = rest
            .match_indices(',')
            .map(|(i, _)| i)
            .chain([rest.len()])
            .find_map(|i| Some((i, decode(&rest[..i]).ok()?)))
            .context("cannot isolate inline TOML field")?;
        let raw = rest[..end].trim();
        let (path, start) = assignment(raw)?;
        ensure!(
            path.len() == 1,
            "cannot safely edit dotted inline TOML keys"
        );
        if let Some(value) = pending.remove(&path[0]) {
            entries.push(if old.get(&path[0]) == Some(&value) {
                raw.to_owned()
            } else {
                replace(raw, start, &value)?
            });
        }
        rest = rest[end..].strip_prefix(',').unwrap_or_default();
    }
    for (k, v) in pending.iter() {
        entries.push(format!("{} = {}", key(k)?, literal(v)?));
    }
    Ok(format!("{{ {} }}", entries.join(", ")))
}

/// Patch existing assignments in place, then insert new fields into their
/// respective sections. Reject the result unless every value matches.
pub fn render(source: &str, next: &Map) -> Result<String> {
    let before = parse(source)?;
    if same(&before, next) {
        return Ok(source.to_owned());
    }
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut output = source[..source.len() - text.len()].to_owned();
    let mut pending = next.clone();
    let mut section = Vec::new();
    let mut positions = BTreeMap::from([(section.clone(), output.len())]);
    let mut rows = BTreeMap::<String, usize>::new();
    let mut keep_row = None;
    for raw in statements(text) {
        let raw = raw?;
        let line = raw.trim_start();
        if line.is_empty() || line.starts_with('#') {
            output.push_str(raw);
            continue;
        }
        if line.starts_with('[') {
            section = header(raw)?;
            let root = section.first().context("missing TOML table name")?;
            // Vibe retains user rows in order and appends its own rows. Keep
            // each retained row verbatim, including any subordinate tables.
            if let Some(old) = before.get(root).and_then(Value::as_array) {
                if section.len() == 1 {
                    let index = rows.entry(root.clone()).or_default();
                    let remaining = pending.get_mut(root).and_then(Value::as_array_mut);
                    keep_row = Some(remaining.is_some_and(|items| {
                        if items.first().is_some_and(|v| Some(v) == old.get(*index)) {
                            items.remove(0);
                            true
                        } else {
                            false
                        }
                    }));
                    *index += 1;
                }
            } else {
                keep_row = None;
                if at_mut(&mut pending, &section).is_some() {
                    output.push_str(raw);
                    positions.insert(section.clone(), output.len());
                }
                continue;
            }
        }
        if let Some(keep) = keep_row {
            if keep {
                output.push_str(raw);
            }
            continue;
        }
        let (mut path, start) = assignment(raw)?;
        let name = path.pop().context("missing TOML key")?;
        let Some(value) = at_mut(&mut pending, &section)
            .and_then(|map| at_mut(map, &path))
            .and_then(|map| map.remove(&name))
        else {
            continue;
        };
        let old = decode(raw)?;
        let existing = path
            .iter()
            .try_fold(&old, |map, k| map.get(k)?.as_object())
            .and_then(|map| map.get(&name));
        if existing == Some(&value) {
            output.push_str(raw);
        } else {
            output.push_str(&replace(raw, start, &value)?);
        }
        positions.insert(section.clone(), output.len());
    }
    for name in rows.keys() {
        if pending
            .get(name)
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
            && next[name].as_array().is_some_and(|rows| !rows.is_empty())
        {
            pending.remove(name);
        }
    }
    let mut insertions = BTreeMap::<usize, String>::new();
    let mut appended = String::new();
    additions(
        &pending,
        next,
        &mut Vec::new(),
        &positions,
        &mut insertions,
        &mut appended,
    )?;
    // Finish the last existing table before writing any new headers.
    if !appended.is_empty() {
        insertions
            .entry(output.len())
            .or_default()
            .push_str(&appended);
    }
    for (offset, mut block) in insertions.into_iter().rev() {
        if offset > source.len() - text.len() && !output[..offset].ends_with('\n') {
            block.insert(0, '\n');
        }
        output.insert_str(offset, &block.replace('\n', newline));
    }
    ensure!(
        same(&parse(&output)?, next),
        "cannot safely apply TOML changes"
    );
    Ok(output)
}

fn additions(
    pending: &Map,
    next: &Map,
    path: &mut Vec<String>,
    positions: &BTreeMap<Vec<String>, usize>,
    insertions: &mut BTreeMap<usize, String>,
    appended: &mut String,
) -> Result<()> {
    let inline = |name: &str| {
        path.len() == 2
            && path[0] == "mcp_servers"
            && !positions
                .keys()
                .any(|key| key.starts_with(path) && key.get(2).is_some_and(|k| k == name))
    };
    let mut values = Map::new();
    let mut rows = Map::new();
    for (name, v) in pending.iter() {
        if path.is_empty()
            && v.as_array()
                .is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_object))
        {
            rows.insert(name.into(), v.clone());
        } else if !v.is_object() || inline(name) {
            values.insert(name.into(), v.clone());
        }
    }
    if !values.is_empty() || next.is_empty() && !positions.contains_key(path) {
        let block = if let Some(&offset) = positions.get(path) {
            insertions.entry(offset).or_default()
        } else {
            let keys = path.iter().map(|k| key(k)).collect::<Result<Vec<_>>>()?;
            appended.push_str(&format!("[{}]\n", keys.join(".")));
            &mut *appended
        };
        block.push_str(&fields(&values)?);
    }
    // Root assignments precede the first header, but new array entries must
    // follow any existing user rows to retain the requested order.
    if !rows.is_empty() {
        appended.push_str(&encode(&rows)?);
    }
    for (name, v) in pending.iter() {
        if let Some(child) = v.as_object()
            && !values.contains_key(name)
        {
            path.push(name.into());
            additions(
                child,
                next[name].as_object().unwrap(),
                path,
                positions,
                insertions,
                appended,
            )?;
            path.pop();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_distinguishes_multiline_text_from_configuration_sections() -> Result<()> {
        let source = concat!(
            "\u{feff}# user's profile\r\n# keep both lines\r\n",
            "prompt = '''first\r\n[client]\r\n# literal\r\nlast'''\r\n",
            "[client]\r\nmodel = 'old'  # current\r\n",
            "headers = { local = 'a,b#c', token = 'keep' }\r\n"
        );
        let mut next = parse(source)?;
        assert_eq!(render(source, &next)?, source);
        let client = table(&mut next, "client")?;
        client.insert("model".into(), "new".into());
        table(client, "headers")?.insert("token".into(), "updated".into());
        let result = render(source, &next)?;
        assert_eq!(
            result,
            source
                .replace("'old'", "\"new\"")
                .replace("'keep'", "\"updated\"")
        );
        Ok(())
    }

    #[test]
    fn appending_managed_tables_keeps_user_rows_first() -> Result<()> {
        let source = concat!(
            "# local provider\n[[providers]]\nname = 'local'  # preserve\n",
            "[providers.options]\nretries = 2\n",
            "[[providers]]\nname = 'crabforge'\nurl = 'old'\n",
            "[ui]\ncolor = 'blue'\n"
        );
        let mut next = parse(source)?;
        let providers = next.get_mut("providers").unwrap().as_array_mut().unwrap();
        providers[1] = json!({"name": "crabforge", "url": "new"});
        next.insert("disabled".into(), json!([]));
        table(&mut next, "ui")?.insert("size".into(), 12.into());
        let text = render(source, &next)?;
        assert!(text.contains("name = 'local'  # preserve\n[providers.options]\nretries = 2"));
        assert!(text.contains("[ui]\ncolor = 'blue'"));
        assert!(same(&parse(&text)?, &next));
        next.insert("providers".into(), json!([]));
        assert!(same(&parse(&render(&text, &next)?)?, &next));
        Ok(())
    }

    #[test]
    fn invalid_or_conflicting_profiles_are_not_overwritten() {
        let next = Map::from_iter([("model", "new")]);
        for source in [
            "model = 'unfinished",
            "model = 'a'\nmodel = 'b'\n",
            "model = 'a'\n[model]\nx = 1\n",
        ] {
            assert!(render(source, &next).is_err(), "{source}");
        }
    }
}
