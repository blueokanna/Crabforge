use super::*;
use regex::Regex;
use std::{fmt::Write, sync::LazyLock};

fn declaration(ext: &str, line: &str) -> bool {
    static SOURCE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
        r"^(?:(?:pub(?:\([^)]*\))?|public|private|protected|static|final|async|unsafe|export|default|abstract|sealed|open|inline|suspend|override|internal|data|local)\s+)*",
        r"(?:fn|def|defp|defmodule|defmacro|func|fun|function|class|impl|struct|enum|trait|mod|type|interface|namespace|const|var|let|record|protocol|extension|object|module|signal|test|typedef|macro_rules!|#define)\s*\b",
        r"|^(?:[\w<>\[\].,?*&:]+\s+)*[\w$]+\s*\([^;]*\)\s*(?::[^;{]*)?\s*(?:async\s*)?\{\s*$"
    )).unwrap()
    });
    let s = line.trim_start();
    match ext {
        "md" | "mdx" | "markdown" => {
            s.starts_with('#') && s.trim_start_matches('#').starts_with(' ')
        }
        "toml" | "ini" | "cfg" => s.starts_with('[') && s.ends_with(']'),
        "yml" | "yaml" => s == line && s.contains(':') && !s.starts_with('#'),
        "scss" | "css" | "less" => s.ends_with('{'),
        "sql" => s
            .get(..6)
            .is_some_and(|w| w.eq_ignore_ascii_case("create") || w.eq_ignore_ascii_case("alter ")),
        _ => {
            !matches!(
                s.split([' ', '(']).next(),
                Some(
                    "if" | "else" | "switch" | "while" | "for" | "catch" | "return" | "try" | "do"
                )
            ) && SOURCE.is_match(s)
        }
    }
}

fn slice(root: &Path, spec: &Value, share: usize, cancel: &CancellationToken) -> Result<String> {
    let file = checked(root, required(spec, "path")?)?;
    ensure!(file.is_file(), "expected a regular file");
    let ext = file
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "avif" | "heic" | "tiff" | "tif"
    ) {
        return Ok("Image file. Use the built-in viewer.".into());
    }
    let bytes = crate::config::read_limited(&file, 4 * 1024 * 1024)?;
    ensure!(!bytes.contains(&0), "binary file");
    let text = std::str::from_utf8(&bytes)?;
    let count = text.lines().count();
    let mut out = format!("{count} lines\n");
    let mut ranges = Vec::new();
    if let Some(input) = spec.get("ranges") {
        let input = input
            .as_array()
            .filter(|v| v.len() <= 64)
            .context("expected up to 64 ranges")?;
        for range in input {
            let [a, b] = range
                .as_array()
                .context("expected a line range")?
                .as_slice()
            else {
                bail!("expected [start, end]")
            };
            let start = crate::json::unsigned(a).context("invalid start")?.max(1);
            let end = crate::json::unsigned(b).context("invalid end")?;
            ensure!(
                start <= count as u64 && (end == 0 || start <= end),
                "invalid range for {count} lines"
            );
            ranges.push((
                start as usize,
                if end == 0 {
                    count
                } else {
                    end.min(count as u64) as usize
                },
            ));
        }
    }
    let mut found = 0;
    if flag(spec, "outline")? || ranges.is_empty() && count > 250 {
        let mut block = false;
        for (i, line) in text.lines().enumerate() {
            if i % 1024 == 0 {
                ensure!(!cancel.is_cancelled(), "cancelled");
            }
            if ext == "go" && line == ")" {
                block = false;
            }
            if declaration(&ext, line)
                || block
                    && line.starts_with('\t')
                    && !line.starts_with("\t\t")
                    && !line.trim_start().starts_with("//")
            {
                if found == 0 {
                    out.push_str("Outline\n");
                }
                writeln!(
                    out,
                    "{}: {}",
                    i + 1,
                    clip(line.trim_end_matches([' ', '{']), 160)
                )?;
                found += 1;
                if found == 120 || out.len() > share / if ranges.is_empty() { 1 } else { 2 } {
                    out.push_str("…\n");
                    break;
                }
            }
            if ext == "go" && matches!(line, "var (" | "type (" | "const (") {
                block = true;
            }
        }
    }
    if ranges.is_empty() && (count <= 250 || found == 0) {
        ranges.push((1, if count <= 250 { count } else { 120 }));
    }
    if !ranges.is_empty() {
        ranges.sort_unstable();
        let mut ranges = ranges.into_iter().peekable();
        for (i, line) in text.lines().enumerate() {
            if i % 1024 == 0 {
                ensure!(!cancel.is_cancelled(), "cancelled");
            }
            let n = i + 1;
            while ranges.peek().is_some_and(|(_, end)| *end < n) {
                ranges.next();
            }
            let Some((start, _)) = ranges.peek() else {
                break;
            };
            if n >= *start {
                writeln!(out, "{n}\t{}", clip(line, share))?;
            }
            if out.len() >= share {
                break;
            }
        }
    }
    Ok(out)
}

pub(super) fn read(root: &Path, files: &[Value], cancel: &CancellationToken) -> String {
    let share = LIMIT / files.len() - 2;
    files
        .iter()
        .take_while(|_| !cancel.is_cancelled())
        .map(|file| {
            let name = required(file, "path").unwrap_or("?");
            let text = slice(root, file, share, cancel).unwrap_or_else(|e| format!("error {e}"));
            clip(&format!("## {name}\n{}", text.trim_end()), share)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}
