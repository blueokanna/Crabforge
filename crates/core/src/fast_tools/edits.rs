use super::*;
use crate::native_settings::Edit;
use std::collections::BTreeMap;

const MAX_FILE: usize = 1024 * 1024;
const MAX_BATCH: usize = 16 * MAX_FILE;

fn eol(text: &str, crlf: bool) -> String {
    if crlf {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_owned()
    }
}

fn replace(current: &str, change: &Value) -> Result<String> {
    let crlf = current.contains("\r\n");
    let candidate = if let Some(content) = change.get("content") {
        ensure!(
            ["old", "new", "replaceAll"]
                .iter()
                .all(|key| change.get(key).is_none()),
            "provide either content or a replacement"
        );
        eol(content.as_str().context("expected text content")?, crlf)
    } else {
        let old = change
            .get("old")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .context("missing old text")?;
        let new = change
            .get("new")
            .and_then(Value::as_str)
            .context("missing new text")?;
        let old = eol(old, crlf);
        let new = eol(new, crlf);
        let count = current.matches(&old).count();
        if count == 0 {
            let first = old.trim().lines().next().unwrap_or_default();
            if !first.is_empty()
                && let Some(index) = current
                    .lines()
                    .position(|s| s.split_whitespace().eq(first.split_whitespace()))
            {
                bail!(
                    "no exact match, check spacing and context near line {}",
                    index + 1
                );
            }
            bail!("old text not found");
        }
        if !flag(change, "replaceAll")? && count > 1 {
            let mut line = 1;
            let mut previous = 0;
            let mut locations = Vec::new();
            for (offset, _) in current.match_indices(&old).take(8) {
                line += memchr::memchr_iter(b'\n', &current.as_bytes()[previous..offset]).count();
                previous = offset;
                locations.push(line.to_string());
            }
            bail!(
                "found {count} matches at lines {}{}, provide more context or use replaceAll",
                locations.join(", "),
                if count > 8 { ", …" } else { "" }
            );
        }
        // Bound expansion before allocating (a short needle may occur a million times).
        ensure!(
            new.len().saturating_mul(count) <= MAX_FILE - (current.len() - count * old.len()),
            "edited file exceeds 1 MiB"
        );
        current.replace(&old, &new)
    };
    ensure!(
        candidate.len() <= MAX_FILE && !candidate.contains('\0'),
        "expected UTF-8 text up to 1 MiB"
    );
    Ok(candidate)
}

fn stage(
    root: &Path,
    changes: &[Value],
    best_effort: bool,
    dry: bool,
    cancel: &CancellationToken,
) -> Result<(String, bool)> {
    let mut files = BTreeMap::<PathBuf, Edit>::new();
    let mut errors = Vec::new();
    let mut size = 0usize;
    for (i, change) in changes.iter().enumerate() {
        ensure!(!cancel.is_cancelled(), "cancelled");
        let mut edit = || -> Result<()> {
            ensure!(
                change.as_object().is_some_and(|m| m
                    .keys()
                    .all(|k| matches!(k, "path" | "content" | "old" | "new" | "replaceAll"))),
                "unknown edit field"
            );
            let path = checked(root, required(change, "path")?)?;
            let file = native_settings::path(&path)?;
            ensure!(
                file.starts_with(root) && file != root,
                "file is outside the workspace"
            );
            let current = files.get(&file);
            let before = if current.is_none() {
                native_settings::read(&file)?
            } else {
                None
            };
            let text = current.map(|e| e.updated.as_str()).or(before.as_deref());
            ensure!(
                text.is_some() || change.get("content").is_some(),
                "use content to create a file"
            );
            let text = text.unwrap_or_default();
            ensure!(!text.contains('\0'), "binary file");
            let updated = replace(text, change)?;
            let total = if current.is_some() {
                size - text.len()
            } else {
                size + text.len()
            } + updated.len();
            ensure!(total <= MAX_BATCH, "edits exceed 16 MiB");
            size = total;
            if let Some(edit) = files.get_mut(&file) {
                edit.updated = updated;
            } else {
                files.insert(
                    file.clone(),
                    Edit {
                        file,
                        before,
                        updated,
                    },
                );
            }
            Ok(())
        };
        if let Err(e) = edit() {
            let name = clip(required(change, "path").unwrap_or("?"), 128);
            errors.push(format!("Edit {} failed in {name}. {e}", i + 1));
        }
    }
    if !errors.is_empty() && !best_effort {
        bail!("Nothing written. {}", errors.join("\n"));
    }
    let edits = files
        .into_values()
        .filter(|e| e.before.as_ref() != Some(&e.updated))
        .collect::<Vec<_>>();
    let mut report = if dry {
        "Dry run, nothing written.\n".to_string()
    } else {
        String::new()
    };
    for error in errors {
        report.push_str(&error);
        report.push('\n');
    }
    for edit in &edits {
        let name = edit.file.strip_prefix(root)?;
        let count = edit.updated.lines().count();
        if let Some(before) = &edit.before {
            let first = before
                .split_inclusive('\n')
                .zip(edit.updated.split_inclusive('\n'))
                .take_while(|(a, b)| a == b)
                .count()
                + 1;
            let delta = count as i64 - before.lines().count() as i64;
            report.push_str(&format!(
                "edit {} (first change at line {first}, {delta:+} lines)\n",
                name.display()
            ));
        } else {
            report.push_str(&format!("create {} ({count} lines)\n", name.display()));
        }
    }
    if edits.is_empty() {
        report.push_str("No changes.");
    }
    if !dry {
        ensure!(!cancel.is_cancelled(), "cancelled");
        native_settings::commit(&edits)?;
    }
    Ok((report, !dry && !edits.is_empty()))
}

pub(super) async fn apply(root: PathBuf, args: &Value) -> Result<String> {
    static WRITER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    ensure!(
        args.as_object().unwrap().keys().all(|k| matches!(
            k,
            "cwd" | "edits" | "dryRun" | "bestEffort" | "verify" | "verifyTimeout"
        )),
        "unknown apply_edits argument"
    );
    let changes = items(args, "edits", 100)?.to_vec();
    let dry = flag(args, "dryRun")?;
    let best = flag(args, "bestEffort")?;
    let timeout = number(args, "verifyTimeout", 120, 900)?;
    let verify = args
        .get("verify")
        .map(|v| {
            v.as_str()
                .filter(|s| s.len() <= 32768 && !s.contains('\0'))
                .context("invalid verify command")
        })
        .transpose()?;
    let guard = WRITER.lock().await;
    let dir = root.clone();
    // Keep another batch on this server from rewriting the inputs between
    // publication and verification, even if the caller cancels during staging.
    let ((report, changed), _guard) = file_job(move |cancel| {
        let result = stage(&dir, &changes, best, dry, &cancel)?;
        Ok((result, guard))
    })
    .await?;
    if changed && let Some(line) = verify.filter(|s| !s.trim().is_empty()) {
        let (_, summary) = checks::check(&root, line, "verify", timeout).await;
        return Ok(format!("{summary}\n{report}"));
    }
    Ok(report)
}
