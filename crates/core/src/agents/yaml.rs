//! YAML documents shared by agent profiles and Markdown front matter.
use crate::json::equivalent;
use anyhow::{Context, Result, ensure};
use nextjson::{
    Map, Value,
    formats::{Format, Yaml},
};

fn decode(source: &str) -> Result<Value> {
    Yaml.decode(source.as_bytes()).map_err(anyhow::Error::msg)
}

pub(crate) fn parse(source: &str) -> Result<Value> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    decode(source).or_else(|error| {
        if !source.contains('#') {
            return Err(error);
        }
        let mut input = String::with_capacity(source.len());
        let mut lines = source.split_inclusive('\n').peekable();
        let mut block = 0;
        while let Some(line) = lines.next() {
            let start = input.len();
            if !line.starts_with(char::is_whitespace) && !line.starts_with('#') {
                block = start;
            }
            if let Some((key, _)) = line.split_once('#')
                && key.ends_with([' ', '\t'])
                && key.trim_end().ends_with(':')
                && lines.peek().is_some_and(|child| {
                    child.len() - child.trim_start().len() > key.len() - key.trim_start().len()
                })
            {
                input.push_str(line.trim_end());
                let before = decode(&input[block..]);
                input.push('.');
                let after = decode(&input[block..]);
                input.truncate(start);
                if let (Ok(before), Ok(after)) = (before, after)
                    && equivalent(&before, &after)
                {
                    input.push_str(key.trim_end());
                    input.push('\n');
                    continue;
                }
            }
            input.push_str(line);
        }
        if input == source {
            Err(error)
        } else {
            decode(&input)
        }
    })
}

pub(crate) fn configuration(source: &str) -> Result<Map> {
    match parse(source)? {
        Value::Null
            if source.trim_start_matches('\u{feff}').lines().all(|line| {
                matches!(line.trim(), "" | "---" | "...") || line.trim_start().starts_with('#')
            }) =>
        {
            Ok(Map::new())
        }
        value => value.into_object().context("expected a YAML mapping"),
    }
}

pub(crate) fn section<'a>(map: &'a mut Map, key: &str) -> Result<&'a mut Map> {
    if !map.contains_key(key) {
        map.insert(key.into(), Value::Object(Map::new()));
    }
    map.get_mut(key)
        .and_then(Value::as_object_mut)
        .with_context(|| format!("expected a YAML mapping for {key}"))
}

// NextJSON 0.1.6 can emit strings such as "1" as plain numbers. Its JSON
// encoding is also valid YAML flow notation. Verify that spelling too.
fn flow(value: &Value) -> Result<String> {
    let text = nextjson::to_string(value).map_err(anyhow::Error::msg)?;
    ensure!(
        equivalent(&parse(&text)?, value),
        "cannot safely encode this YAML value"
    );
    Ok(text)
}

pub(crate) fn render(value: &Value) -> Result<String> {
    let bytes = Yaml.encode(value).map_err(anyhow::Error::msg)?;
    let text = String::from_utf8(bytes)?.replace("\n\n", "\n");
    if parse(&text).is_ok_and(|decoded| equivalent(&decoded, value)) {
        return Ok(text);
    }
    Ok(format!("{}\n", flow(value)?))
}

fn indented(text: &str, indent: &str) -> String {
    text.lines()
        .map(|line| format!("{indent}{line}\n"))
        .collect()
}

// Work only at the indentation of this block. NextJSON provides the ordered
// fields and values. Ambiguous layouts must never be written back unchecked.
fn entries(text: &str, indent: usize) -> Vec<&str> {
    let mut offsets = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.len() - line.trim_start().len() == indent
            && !line.trim_start().starts_with('#')
            && !line.trim().is_empty()
        {
            offsets.push(offset);
        }
        offset += line.len();
    }
    offsets.push(text.len());
    offsets.windows(2).map(|w| &text[w[0]..w[1]]).collect()
}

fn changed_entry(entry: &str, prefix: &str, old: &Value, new: &Value) -> Result<String> {
    let (line, children) = entry.split_once('\n').unwrap_or((entry, ""));
    let rest = line
        .strip_prefix(prefix)
        .context("unsupported YAML field layout")?;
    if (rest.trim().is_empty() || rest.trim_start().starts_with('#'))
        && !children.trim().is_empty()
        && ((old.is_object() && new.is_object()) || (old.is_array() && new.is_array()))
    {
        return Ok(format!("{line}\n{}", patch(children, old, new)?));
    }
    // Only reuse a trailing comment if the preceding text is the original value.
    let comment = rest
        .match_indices('#')
        .find_map(|(i, _)| {
            let before = rest[..i].trim_end();
            (before.len() < i && parse(before).is_ok_and(|v| equivalent(&v, old)))
                .then_some(&rest[before.len()..])
        })
        .unwrap_or("");
    let tail = if children
        .lines()
        .all(|s| s.trim().is_empty() || s.trim_start().starts_with('#'))
    {
        children
    } else {
        ""
    };
    let space = &rest[..rest.len() - rest.trim_start().len()];
    let space = if space.is_empty() { " " } else { space };
    let token = match new {
        Value::Object(_) | Value::Array(_) => flow(new)?,
        Value::String(s)
            if !rest.trim_start().starts_with(['\'', '"'])
                && s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/_-.:".contains(&b))
                && !s.ends_with(':')
                && parse(s).is_ok_and(|v| v == *new) =>
        {
            s.clone()
        }
        _ => render(new)?.trim_end().to_owned(),
    };
    Ok(format!("{prefix}{space}{token}{comment}\n{tail}"))
}

fn patch(text: &str, old: &Value, new: &Value) -> Result<String> {
    if equivalent(old, new) {
        return Ok(text.to_owned());
    }
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        if !line.trim().is_empty() && !line.trim_start().starts_with('#') && line.trim() != "---" {
            break;
        }
        out.push_str(line);
    }
    let body = &text[out.len()..];
    let indent = &body[..body.len() - body.trim_start_matches(' ').len()];
    if body.trim_start().starts_with(['[', '{']) {
        let token = body.trim_start();
        let end = token
            .rfind(if old.is_array() { ']' } else { '}' })
            .context("invalid YAML flow collection")?
            + 1;
        ensure!(
            equivalent(&parse(&token[..end])?, old),
            "ambiguous YAML flow collection"
        );
        let replacement =
            if old.as_array().is_some_and(Vec::is_empty) && token[end..].trim().is_empty() {
                indented(&render(new)?, indent)
            } else {
                format!("{indent}{}{}", flow(new)?, &token[end..])
            };
        out.push_str(&replacement);
        return Ok(out);
    }
    let rows = entries(body, indent.len());
    match (old, new) {
        (Value::Object(before), Value::Object(after)) => {
            ensure!(
                before.len() == rows.len(),
                "duplicate or unsupported YAML fields"
            );
            for ((key, value), row) in before.iter().zip(rows) {
                match after.get(key) {
                    Some(next) if equivalent(value, next) => out.push_str(row),
                    Some(next) => {
                        let line = row.lines().next().context("missing YAML key")?;
                        let prefix = line
                            .match_indices(':')
                            .find_map(|(i, _)| {
                                let name = line[..i].trim();
                                (name == key
                                    || name.starts_with(['\'', '"'])
                                        && decode(name).is_ok_and(|v| v.as_str() == Some(key)))
                                .then_some(&line[..=i])
                            })
                            .context("unsupported YAML key layout")?;
                        out.push_str(&changed_entry(row, prefix, value, next)?);
                    }
                    None => (),
                }
            }
            for (key, value) in after.iter().filter(|(key, _)| !before.contains_key(key)) {
                let entry = Value::Object([(key, value.clone())].into_iter().collect());
                let encoded = render(&entry)?;
                if encoded.starts_with('{') {
                    ensure!(
                        key.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
                        "unsupported YAML key"
                    );
                    out.push_str(&format!("{indent}{key}: {}\n", flow(value)?));
                } else {
                    out.push_str(&indented(&encoded, indent));
                }
            }
            if after.is_empty() && !indent.is_empty() {
                out.push_str(&format!("{indent}{{}}\n"));
            }
        }
        (Value::Array(before), Value::Array(after)) => {
            ensure!(
                before.len() == rows.len(),
                "unsupported YAML sequence layout"
            );
            let mut available: Vec<_> = before.iter().zip(rows).collect();
            for (index, item) in after.iter().enumerate() {
                if let Some(i) = available.iter().position(|(v, _)| equivalent(v, item)) {
                    out.push_str(available.remove(i).1);
                } else if before.len() == after.len()
                    && !available.is_empty()
                    && available[0].0 == &before[index]
                    && item.is_object()
                    && before[index].is_object()
                {
                    let (prior, row) = available.remove(0);
                    let prefix = format!("{indent}-");
                    let tail = row
                        .strip_prefix(&prefix)
                        .context("invalid YAML list item")?;
                    if let Some(children) = tail.strip_prefix('\n') {
                        out.push_str(&format!("{prefix}\n{}", patch(children, prior, item)?));
                    } else if tail.trim_start().starts_with('{') {
                        out.push_str(&changed_entry(row, &prefix, prior, item)?);
                    } else {
                        let block = format!("{indent} {tail}");
                        let updated = patch(&block, prior, item)?;
                        out.push_str(&format!("{prefix} {}", updated.trim_start()));
                    }
                } else {
                    let entry = render(&Value::Array(vec![item.clone()]))?;
                    if entry.starts_with('[') {
                        out.push_str(&format!("{indent}- {}\n", flow(item)?));
                    } else {
                        out.push_str(&indented(&entry, indent));
                    }
                }
            }
            if after.is_empty() {
                out.push_str(&format!("{indent}[]\n"));
            }
        }
        _ => anyhow::bail!("unsupported YAML document shape"),
    }
    Ok(out)
}

pub(crate) fn edit(source: &str, expected: &Value) -> Result<String> {
    let raw = source.strip_prefix('\u{feff}').unwrap_or(source);
    let original = if expected.is_object() {
        Value::Object(configuration(raw)?)
    } else {
        parse(raw)?
    };
    if equivalent(&original, expected) {
        return Ok(source.to_owned());
    }
    let mut text = raw.replace("\r\n", "\n");
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let mut end = text.len();
    let mut offset = end;
    for line in text.split_inclusive('\n').rev() {
        offset -= line.len();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.trim_end() == "..." {
            end = offset;
        }
        break;
    }
    let mut output = patch(&text[..end], &original, expected)?;
    output.push_str(&text[end..]);
    if raw.contains("\r\n") {
        output = output.replace('\n', "\r\n");
    }
    if source.starts_with('\u{feff}') {
        output.insert(0, '\u{feff}');
    }
    let actual = if expected.is_object() {
        Value::Object(configuration(&output)?)
    } else {
        parse(&output)?
    };
    ensure!(
        equivalent(&actual, expected),
        "edited YAML did not preserve all document values"
    );
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn profile_scalars_aliases_and_block_strings_round_trip() -> Result<()> {
        let source = "model: &role [!!str 3, '01', !!bool 'TRUE', 18446744073709551615, -3, ~]\ncopy: *role\nnote: |-\n  one\n  two\n";
        let doc = parse(source)?;
        assert_eq!(doc["model"], json!(["3", "01", true, u64::MAX, -3, null]));
        assert_eq!(doc["model"], doc["copy"]);
        assert_eq!(doc["note"].as_str(), Some("one\ntwo"));
        assert_eq!(parse(&render(&doc)?)?, doc);
        for invalid in [
            "a: 1\n---\nb: 2",
            "value: *missing",
            "value: !fallback [a, b]",
            "value: !!int 'one'",
        ] {
            assert!(configuration(invalid).is_err(), "{invalid}");
        }
        Ok(())
    }

    #[test]
    fn edits_keep_quoted_keys_section_comments_and_document_markers() -> Result<()> {
        let source = concat!(
            "\u{feff}---\r\nnote: |-\r\n  literal: # keep this text\r\n    text\r\n",
            "'advisor': # local options\r\n",
            "  \"enabled\": false # retain\r\n  retries: 3\r\n...\r\n# end\r\n"
        );
        let mut expected = configuration(source)?;
        assert_eq!(
            expected["note"].as_str(),
            Some("literal: # keep this text\n  text")
        );
        section(&mut expected, "advisor")?.insert("enabled".into(), true.into());
        assert_eq!(
            edit(source, &Value::Object(expected))?,
            source.replace("false", "true")
        );
        Ok(())
    }

    #[test]
    fn edits_preserve_unknown_fields_and_refuse_ambiguous_changes() -> Result<()> {
        let source = "# header\nother: {id: 7} # keep\nadvisor:\n  enabled: false # edit\n";
        let mut expected = configuration(source)?;
        let section = section(&mut expected, "advisor")?;
        section.insert("enabled".into(), true.into());
        section.insert("syncBacklog".into(), "1".into());
        let edited = edit(source, &Value::Object(expected))?;
        assert!(edited.starts_with(&source.replace("false", "true")));
        assert_eq!(
            parse(&edited)?["advisor"]["syncBacklog"].as_str(),
            Some("1")
        );
        assert!(edit("key: a\nkey: b\n", &json!({"key":"c"})).is_err());
        Ok(())
    }
}
