use super::*;
use regex::{Regex, RegexBuilder};
use std::{
    fmt::Write,
    time::{Duration, Instant},
};

const MAX_PATHS: usize = 100_000;

pub(super) fn skip(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".hg"
            | ".svn"
            | "node_modules"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".next"
            | ".turbo"
            | ".cache"
            | "target"
            | "dist"
            | "build"
            | ".gradle"
            | ".dart_tool"
            | ".idea"
            | "Pods"
            | "DerivedData"
    )
}

fn glob(pattern: &str) -> Result<Regex> {
    let pattern = pattern.trim_start_matches("./");
    ensure!(!pattern.is_empty() && pattern.len() <= 1024, "invalid glob");
    let mut re = String::from("^");
    if !pattern.contains('/') {
        re.push_str("(?:.*/)?");
    }
    let mut chars = pattern.chars().peekable();
    let mut brace = false;
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.next_if_eq(&'*').is_some() => {
                re.push_str(if chars.next_if_eq(&'/').is_some() {
                    "(?:.*/)?"
                } else {
                    ".*"
                });
            }
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            '[' if chars.clone().any(|c| c == ']') => {
                let negated = chars.next_if_eq(&'!').is_some();
                let mut class = String::new();
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                    ensure!(c != '/', "invalid glob character class");
                    if c == '-' {
                        class.push(c);
                    } else {
                        class.push_str(&regex::escape(&c.to_string()));
                    }
                }
                ensure!(!class.is_empty(), "empty glob character class");
                re.push_str(if negated { "[[^" } else { "[[" });
                re.push_str(&class);
                re.push_str("]&&[^/]]");
            }
            '{' if !brace => {
                re.push_str("(?:");
                brace = true;
            }
            ',' if brace => re.push('|'),
            '}' if brace => {
                re.push(')');
                brace = false;
            }
            _ => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Ok(RegexBuilder::new(&re)
        .size_limit(512 * 1024)
        .dfa_size_limit(256 * 1024)
        .build()?)
}

struct Query {
    path: String,
    filter: Option<Regex>,
    names: Option<Regex>,
    lines: Option<Regex>,
    remaining: usize,
    context: usize,
    text: String,
}

impl Query {
    fn parse(v: &Value) -> Result<Self> {
        let pattern = required(v, "pattern")?;
        ensure!(pattern.len() <= 4096, "search pattern too long");
        let kind = required(v, "kind")?;
        let (names, lines) = match kind {
            "glob" => (Some(glob(pattern)?), None),
            "regex" | "text" => {
                let source = if kind == "text" {
                    regex::escape(pattern)
                } else {
                    pattern.to_owned()
                };
                (
                    None,
                    Some(
                        RegexBuilder::new(&source)
                            .case_insensitive(flag(v, "ignoreCase")?)
                            .size_limit(512 * 1024)
                            .dfa_size_limit(256 * 1024)
                            .build()?,
                    ),
                )
            }
            _ => bail!("unknown search kind"),
        };
        let path = v
            .get("path")
            .map(|s| s.as_str().context("expected search path"))
            .transpose()?
            .unwrap_or_default()
            .replace('\\', "/");
        ensure!(
            path.len() <= 4096
                && Path::new(&path)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
            "use a relative workspace path"
        );
        let filter = v
            .get("glob")
            .map(|s| glob(s.as_str().context("expected glob")?))
            .transpose()?;
        Ok(Self {
            path: path
                .trim_start_matches("./")
                .trim_end_matches('/')
                .to_owned(),
            filter,
            names,
            lines,
            remaining: number(v, "max", 40, 200)? as usize,
            context: number(v, "context", 0, 5)? as usize,
            text: String::new(),
        })
    }

    fn accepts(&self, name: &str) -> bool {
        self.remaining > 0
            && (self.path.is_empty()
                || self.path == "."
                || name == self.path
                || name
                    .strip_prefix(&self.path)
                    .is_some_and(|s| s.starts_with('/')))
            && self.filter.as_ref().is_none_or(|re| re.is_match(name))
    }

    fn scan(
        &mut self,
        name: &str,
        text: &str,
        share: usize,
        deadline: Instant,
        cancel: &CancellationToken,
    ) {
        let Some(re) = &self.lines else { return };
        let mut past = std::collections::VecDeque::with_capacity(self.context);
        let mut through = 0;
        for (i, line) in text.lines().enumerate() {
            if self.text.len() >= share {
                break;
            }
            if i % 1024 == 0 && (cancel.is_cancelled() || Instant::now() >= deadline) {
                self.text.push_str("[scan limit reached]");
                break;
            }
            let n = i + 1;
            if self.remaining > 0
                && let Some(hit) = re.find(line)
            {
                for (num, s) in past.drain(..) {
                    let _ = writeln!(self.text, "  {name}:{num}- {s}");
                }
                // Even in minified files the excerpt should show the hit.
                let excerpt = if line.len() > 320 && hit.end() > 280 {
                    let start = line.floor_char_boundary(hit.start().saturating_sub(80));
                    format!("…{}", clip(&line[start..], 317))
                } else {
                    clip(line, 320)
                };
                let _ = writeln!(self.text, "{name}:{n}: {excerpt}");
                self.remaining -= 1;
                through = n + self.context;
            } else if n <= through {
                let _ = writeln!(self.text, "  {name}:{n}- {}", clip(line, 320));
            } else if self.remaining == 0 {
                break;
            } else if self.context > 0 {
                if past.len() == self.context {
                    past.pop_front();
                }
                past.push_back((n, clip(line, 320)));
            }
        }
    }
}

fn walk(root: &Path, deadline: Instant, cancel: &CancellationToken) -> Result<Vec<String>> {
    let mut paths = vec![root.to_path_buf()];
    let mut names = Vec::new();
    let mut budget = 8 * 1024 * 1024;
    while let Some(dir) = paths.pop() {
        // A nested repository has its own ignore rules. Only search it with
        // Git when it is explicitly selected as the workspace.
        if dir.join(".git").try_exists()? {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            ensure!(!cancel.is_cancelled(), "cancelled");
            let path = entry?.path();
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            if is_link(&meta) {
                continue;
            }
            let relative = path.strip_prefix(root)?;
            let Some(name) = relative.to_str() else {
                continue;
            };
            ensure!(
                name.len() <= budget
                    && paths.len() + names.len() < MAX_PATHS
                    && Instant::now() < deadline,
                "workspace too large, narrow cwd"
            );
            budget -= name.len();
            if meta.is_dir()
                && relative.components().count() < 64
                && !skip(path.file_name().unwrap().to_str().unwrap_or_default())
            {
                paths.push(path);
            } else if meta.is_file() {
                names.push(name.replace('\\', "/"));
            }
        }
    }
    Ok(names)
}

// Enumerate and read files once for the whole batch. A large query cannot
// consume the response budget reserved for the remaining searches.
fn scan(
    root: &Path,
    names: Option<String>,
    queries: &[Value],
    cancel: &CancellationToken,
) -> Result<Vec<String>> {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut searches = queries.iter().map(Query::parse).collect::<Vec<_>>();
    let share = LIMIT / queries.len();
    let mut files = match names {
        Some(s) => {
            ensure!(
                s.is_empty() || s.ends_with('\0') && s.matches('\0').count() <= MAX_PATHS,
                "too many files, narrow cwd"
            );
            s.split_terminator('\0').map(String::from).collect()
        }
        None => walk(root, deadline, cancel)?,
    };
    files.sort_unstable();
    files.dedup();
    let mut budget: usize = 128 * 1024 * 1024;
    for name in files {
        ensure!(!cancel.is_cancelled(), "cancelled");
        if searches
            .iter()
            .flatten()
            .all(|q| q.remaining == 0 || q.text.len() >= share)
        {
            break;
        }
        if budget == 0 || Instant::now() >= deadline {
            for q in searches.iter_mut().flatten() {
                q.text.push_str("[scan limit reached]");
            }
            break;
        }
        let mut need_text = false;
        for q in searches
            .iter_mut()
            .flatten()
            .filter(|q| q.text.len() < share && q.accepts(&name))
        {
            if let Some(re) = &q.names {
                if re.is_match(&name) {
                    let _ = writeln!(q.text, "{name}");
                    q.remaining -= 1;
                }
            } else {
                need_text = true;
            }
        }
        if !need_text {
            continue;
        }
        let Ok(file) = checked(root, &name) else {
            continue;
        };
        let Ok(meta) = file.metadata() else { continue };
        if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
            continue;
        }
        let Ok(bytes) = crate::config::read_limited(&file, 2 * 1024 * 1024) else {
            continue;
        };
        budget = budget.saturating_sub(bytes.len());
        if bytes.contains(&0) {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        for q in searches.iter_mut().flatten().filter(|q| q.accepts(&name)) {
            ensure!(!cancel.is_cancelled(), "cancelled");
            q.scan(&name, text, share, deadline, cancel);
        }
    }
    Ok(searches
        .into_iter()
        .map(|q| match q {
            Ok(q) if q.text.is_empty() => "no matches".into(),
            Ok(q) => q.text,
            Err(e) => format!("error {e}"),
        })
        .collect())
}

fn in_work_tree(root: &Path) -> Result<bool> {
    for parent in root.ancestors() {
        match parent.join(".git").symlink_metadata() {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

// Git accepts abbreviated long options. Only accept complete display or
// filter options, with a narrower set for commands that can modify refs.
fn git_option(sub: &str, word: &str) -> bool {
    let option = word.split('=').next().unwrap_or_default();
    let count = word
        .strip_prefix("-n")
        .is_some_and(|n| n.parse::<u16>().is_ok());
    match sub {
        "cat-file" => return true, // exact arguments checked by git_query
        "branch" | "tag" => {
            let listing = [
                "--list",
                "-l",
                "--contains",
                "--no-contains",
                "--merged",
                "--no-merged",
                "--points-at",
                "--sort",
                "--format",
                "--no-color",
                "--column",
                "--no-column",
                "-i",
                "--ignore-case",
            ];
            let branch = [
                "--show-current",
                "-a",
                "-r",
                "--all",
                "--remotes",
                "-v",
                "-vv",
                "--verbose",
            ];
            return listing.contains(&option)
                || sub == "branch" && branch.contains(&option)
                || sub == "tag" && (word == "-n" || count);
        }
        "shortlog" if matches!(option, "-sn" | "-ns" | "-sne" | "--numbered" | "--email") => {
            return true;
        }
        "blame"
            if word == "-L"
                || word
                    .strip_prefix("-L")
                    .is_some_and(|r| r.split(',').all(|n| n.parse::<u32>().is_ok())) =>
        {
            return true;
        }
        _ => (),
    }
    let display = [
        "--",
        "-s",
        "-b",
        "-sb",
        "-n",
        "-p",
        "-l",
        "-v",
        "-vv",
        "-a",
        "-r",
        "-i",
        "-E",
        "-F",
        "-e",
        "--short",
        "--branch",
        "--stat",
        "--cached",
        "--staged",
        "--name-only",
        "--name-status",
        "--oneline",
        "--graph",
        "--all",
        "--decorate",
        "--max-count",
        "--since",
        "--until",
        "--author",
        "--grep",
        "--format",
        "--pretty",
        "--porcelain",
        "--abbrev-ref",
        "--show-toplevel",
        "--verify",
        "--others",
        "--exclude-standard",
        "--no-color",
        "--no-merges",
        "--reverse",
        "--summary",
        "--check",
    ];
    display.contains(&option)
        || count
        || word
            .strip_prefix('-')
            .is_some_and(|n| n.parse::<u16>().is_ok())
}

async fn git_query(root: &Path, q: &Value, repository: bool) -> Result<String> {
    let pattern = required(q, "pattern")?.trim();
    ensure!(pattern.len() <= 4096, "Git query too long");
    let words = shlex::split(pattern.strip_prefix("git ").unwrap_or(pattern))
        .context("invalid Git arguments")?;
    let (sub, mut rest) = words.split_first().context("missing Git command")?;
    let mut args = vec![sub.as_str()];
    match sub.as_str() {
        "status" | "ls-files" | "rev-parse" | "ls-tree" | "describe" | "merge-base" => (),
        "log" | "diff" | "show" | "shortlog" => args.extend(["--no-ext-diff", "--no-textconv"]),
        "blame" => args.push("--no-textconv"),
        "grep" => args.extend(["-n", "--no-textconv"]),
        "cat-file" => ensure!(
            matches!(rest, [flag, object] if matches!(flag.as_str(), "-t" | "-s" | "-p" | "-e") && !object.starts_with('-')),
            "expected cat-file -t, -s, -p or -e and one object"
        ),
        "reflog" => {
            if let Some((action, tail)) = rest.split_first() {
                match action.as_str() {
                    "show" => rest = tail,
                    "expire" | "delete" | "drop" | "write" => {
                        bail!("expected a read-only Git command")
                    }
                    _ => (),
                }
            }
            args.extend(["show", "--no-ext-diff", "--no-textconv"]);
        }
        "branch" if rest == ["--show-current"] => (),
        "branch" | "tag" => args.push("--list"),
        _ => bail!("expected a read-only Git command"),
    }
    for word in rest {
        ensure!(
            !word.starts_with('-') || git_option(sub, word),
            "unsupported read-only Git option"
        );
        ensure!(
            !Path::new(word).is_absolute() && !word.split(['/', '\\']).any(|s| s == ".."),
            "expected workspace path"
        );
        args.push(word);
    }
    // Outside a repository `git diff` can silently become a filesystem diff.
    ensure!(repository, "expected a Git working tree");
    let out = checks::git(root, &args, 20).await?;
    Ok(match (sub.as_str(), out.is_empty()) {
        ("grep", true) => "no matches".into(),
        (_, true) => "(nothing)".into(),
        _ => out,
    })
}

pub(super) async fn batch(root: PathBuf, args: &Value) -> Result<String> {
    let queries = items(args, "queries", 20)?;
    let repository = in_work_tree(&root)?;
    let is_git = |q: &Value| q.get("kind").and_then(Value::as_str) == Some("git");
    let files = async {
        if queries.iter().all(is_git) {
            return Ok(vec![String::new(); queries.len()]);
        }
        // Never broaden the search to ignored files if Git times out, is
        // unavailable or fails to read the repository index.
        let names = if repository {
            Some(
                checks::git(
                    &root,
                    &[
                        "ls-files",
                        "-z",
                        "--cached",
                        "--others",
                        "--exclude-standard",
                    ],
                    15,
                )
                .await
                .context("Git could not enumerate workspace files")?,
            )
        } else {
            None
        };
        let dir = root.clone();
        let jobs = queries.to_vec();
        file_job(move |cancel| scan(&dir, names, &jobs, &cancel)).await
    };
    let git = futures_util::future::join_all(
        queries
            .iter()
            .filter(|q| is_git(q))
            .map(|q| git_query(&root, q, repository)),
    );
    let (files, git) = tokio::join!(files, git);
    let mut git = git.into_iter();
    let mut results = Vec::new();
    for (i, (q, text)) in queries.iter().zip(files?).enumerate() {
        let result = if is_git(q) {
            git.next().unwrap().unwrap_or_else(|e| format!("error {e}"))
        } else {
            text
        };
        let kind = required(q, "kind")?;
        let pattern = clip(required(q, "pattern")?, 100);
        let filter = q
            .get("glob")
            .and_then(Value::as_str)
            .map(|s| format!(" ({})", clip(s, 64)))
            .unwrap_or_default();
        results.push(clip(
            &format!(
                "## {}. {kind} {pattern}{filter}\n{}",
                i + 1,
                result.trim_end()
            ),
            LIMIT / queries.len() - 2,
        ));
    }
    Ok(results.join("\n\n"))
}
