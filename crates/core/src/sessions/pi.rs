use super::{
    MAX_EXCERPT_SCAN, Messages, concise, decode_line, message_parts, message_title, string,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Decoder, Value};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    env,
    io::{BufRead, BufReader, Read, Seek},
    path::{Path, PathBuf},
};

pub(super) fn is_shared_root(path: &Path) -> bool {
    env::var_os("PI_CODING_AGENT_SESSION_DIR").is_some_and(|base| path == Path::new(&base))
        || env::var_os("PI_CODING_AGENT_DIR")
            .is_some_and(|base| path == PathBuf::from(base).join("sessions"))
}

fn user_message(row: &Value) -> bool {
    string(row, "/type") == "message" && string(row, "/message/role") == "user"
}

// Most files only need an identity check. Borrow the header strings and skip
// unrelated metadata. Discovery and branch replay use the same validation.
enum Header<'a> {
    Slot(Cow<'a, str>),
    Session {
        id: Cow<'a, str>,
        cwd: Cow<'a, str>,
        version: u64,
        title: Cow<'a, str>,
    },
}

fn header(line: &[u8]) -> Option<Header<'_>> {
    if !crate::json::within_tree_limit(line) {
        return None;
    }
    let bytes = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
    let mut d = Decoder::new(bytes);
    let (mut kind, mut id, mut cwd, mut title) = (None, None, None, None);
    let (mut version, mut slot, mut updated, mut pad) = (None, false, false, false);
    d.begin_object().ok()?;
    while let Some(key) = d.object_key().ok()? {
        match key.as_ref() {
            "type" if kind.is_none() => kind = Some(d.string().ok()?),
            "id" if id.is_none() => id = Some(d.string().ok()?),
            "cwd" if cwd.is_none() => cwd = Some(d.string().ok()?),
            "version" if version.is_none() => version = Some(d.number().ok()?.as_u64()?),
            "type" | "id" | "cwd" | "version" => return None,
            "title" | "updatedAt" | "pad"
                if bytes[d.save().pos()..]
                    .trim_ascii_start()
                    .starts_with(b"\"") =>
            {
                let text = d.string().ok()?;
                match key.as_ref() {
                    "title" => title = Some(text),
                    "updatedAt" => updated = true,
                    _ => pad = true,
                }
            }
            "v" if bytes[d.save().pos()..].trim_ascii_start().starts_with(b"1") => {
                slot = d.number().ok()?.as_u64() == Some(1)
            }
            _ => d.skip_value().ok()?,
        }
        if !d.object_entry_sep().ok()? {
            break;
        }
    }
    d.end_object().ok()?;
    d.end().ok()?;
    let version = version.unwrap_or(1);
    match kind?.as_ref() {
        "title" if slot && updated && pad => Some(Header::Slot(title?)),
        "session" if (1..=3).contains(&version) => Some(Header::Session {
            id: id.filter(|s| !s.is_empty())?,
            cwd: cwd.filter(|s| !s.is_empty())?,
            version,
            title: title.unwrap_or_default(),
        }),
        _ => None,
    }
}

pub(super) fn read_header(
    source: impl Read,
    omp: bool,
    shared: bool,
    need_title: bool,
) -> Result<Option<(String, String, String)>> {
    let mut reader = BufReader::new(source);
    let mut line = Vec::new();
    reader.read_until(b'\n', &mut line)?;
    let mut title = String::new();
    let mut slot = false;
    let first = match header(&line) {
        Some(Header::Slot(value)) if omp => {
            slot = true;
            if need_title {
                title = concise(&value);
            }
            line.clear();
            reader.read_until(b'\n', &mut line)?;
            header(&line)
        }
        other if !shared => other,
        _ => None,
    };
    let Some(Header::Session {
        id,
        cwd,
        title: label,
        ..
    }) = first
    else {
        return Ok(None);
    };
    if !need_title {
        return Ok(Some((id.into_owned(), String::new(), String::new())));
    }
    if omp && title.is_empty() {
        title = concise(&label);
    }
    let (id, cwd) = (id.into_owned(), cwd.into_owned());
    let mut prompt = String::new();
    while title.is_empty() || (omp && !slot) {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Some(row) = decode_line(&line) else {
            continue;
        };
        if omp && !slot && string(&row, "/type") == "title_change" {
            title = concise(string(&row, "/title"));
        }
        if prompt.is_empty() && user_message(&row) {
            prompt = message_title(message_parts(row.pointer("/message/content")));
            if !omp || slot {
                break;
            }
        }
    }
    if title.is_empty() {
        title = prompt;
    }
    Ok((!title.is_empty()).then_some((id, cwd, title)))
}

struct Entry {
    parent: usize,
    content: Content,
}

enum Content {
    Message { id: String, record: Record },
    Edit(String),
    Reset,
}

pub(super) fn user_messages(
    source: impl Read + Seek,
    omp: bool,
    shared: bool,
    expected: &str,
    active: &dyn Fn() -> bool,
) -> Result<(String, Vec<String>)> {
    let mut cwd = String::new();
    let mut messages = Messages::default();
    visit_branch(
        source,
        omp,
        expected,
        Projection::User {
            cwd: &mut cwd,
            shared,
        },
        active,
        |message| {
            if string(message, "/role") == "user" {
                messages.push(message_parts(message.get("content")));
            }
            Ok(messages.chars < super::MAX_EXCERPT_CHARS)
        },
    )?;
    Ok((cwd, messages.values))
}

// Branch selection needs the final leaf, edits and reset boundaries. Keep a
// location instead of projecting every tool result on every branch. Verify
// the selected bytes on the same open file before exposing them to callers.
struct Record {
    start: u32,
    len: u32,
    digest: [u8; 16],
}

pub(super) enum Projection<'a> {
    User { cwd: &'a mut String, shared: bool },
    Conversation,
}

impl Projection<'_> {
    // Check the role as we skip the message contents. A tool result can itself
    // contain user messages, escaped strings or a copy of the whole request.
    fn message(&self, d: &mut Decoder<'_>, bytes: &[u8]) -> nextjson::Result<bool> {
        if !bytes[d.save().pos()..].trim_ascii_start().starts_with(b"{") {
            d.skip_value()?;
            return Ok(false);
        }
        let mut role = None;
        d.begin_object()?;
        while let Some(key) = d.object_key()? {
            if key == "role" {
                if role.is_some() {
                    return Err(nextjson::Error::duplicate_field("role"));
                }
                if bytes[d.save().pos()..]
                    .trim_ascii_start()
                    .starts_with(b"\"")
                {
                    role = Some(d.string()?);
                } else {
                    // Extension records may have a non-string role. Preserve
                    // their branch links without attributing text to a user.
                    d.skip_value()?;
                    role = Some(Cow::Borrowed(""));
                }
            } else {
                d.skip_value()?;
            }
            if !d.object_entry_sep()? {
                break;
            }
        }
        d.end_object()?;
        Ok(matches!(self, Self::Conversation) || role.as_deref() == Some("user"))
    }
}

fn fingerprint(bytes: &[u8]) -> [u8; 16] {
    ring::digest::digest(&ring::digest::SHA256, bytes).as_ref()[..16]
        .try_into()
        .unwrap()
}

pub(super) fn visit_branch(
    source: impl Read + Seek,
    omp: bool,
    expected: &str,
    projection: Projection<'_>,
    active: &dyn Fn() -> bool,
    mut visit: impl FnMut(&Value) -> Result<bool>,
) -> Result<()> {
    let mut source = super::ScanReader { source, active };
    let branch = active_messages(&mut source, omp, expected, projection, active)?;
    if branch.is_empty() {
        return Ok(());
    }
    source.rewind()?;
    let mut reader = BufReader::new(source);
    let mut pos = 0;
    let mut line = Vec::new();
    for record in branch {
        ensure!(active(), "session scan cancelled");
        if record.start != pos {
            reader.seek_relative(i64::from(record.start - pos))?;
        }
        pos = record.start + record.len;
        line.resize(record.len as usize, 0);
        reader.read_exact(&mut line)?;
        ensure!(
            fingerprint(&line) == record.digest,
            "Pi session changed while reading"
        );
        let message = decode_line(&line).context("invalid Pi message")?;
        if !visit(&message)? {
            break;
        }
    }
    Ok(())
}

// Borrow branch metadata directly from the JSONL buffer. The outer Option
// distinguishes a missing link from an explicit null (the root of the tree).
#[derive(Default)]
struct Metadata<'a> {
    kind: Cow<'a, str>,
    id: Cow<'a, str>,
    parent: Option<Option<Cow<'a, str>>>,
    leaf: Option<Option<Cow<'a, str>>>,
    target: Cow<'a, str>,
    message: Option<std::ops::Range<usize>>,
}

fn metadata<'a>(line: &'a [u8], projection: &Projection<'_>) -> nextjson::Result<Metadata<'a>> {
    let bytes = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
    let bom = line.len() - bytes.len();
    let mut d = Decoder::new(bytes);
    let mut row = Metadata::default();
    let mut fields = 0_u8;
    d.begin_object()?;
    while let Some(key) = d.object_key()? {
        // An ambiguous parent, leaf or message can change the selected branch.
        let field = match key.as_ref() {
            "type" => 1,
            "id" => 2,
            "targetId" => 4,
            "parentId" => 8,
            "activeLeafId" => 16,
            "message" => 32,
            _ => 0,
        };
        if fields & field != 0 {
            return Err(nextjson::Error::custom("duplicate Pi session field"));
        }
        fields |= field;
        match key.as_ref() {
            "type" | "id" | "targetId" | "parentId" | "activeLeafId" => {
                // Legacy linear logs do not require string IDs. Validate links
                // only when the selected format actually uses them.
                let value = match bytes[d.save().pos()..].trim_ascii_start().first() {
                    Some(b'"') => Some(Some(d.string()?)),
                    Some(b'n') => {
                        d.unit()?;
                        Some(None)
                    }
                    _ => {
                        d.skip_value()?;
                        None
                    }
                };
                match key.as_ref() {
                    "parentId" => row.parent = value,
                    "activeLeafId" => row.leaf = value,
                    "type" => row.kind = value.flatten().unwrap_or_default(),
                    "id" => row.id = value.flatten().unwrap_or_default(),
                    _ => row.target = value.flatten().unwrap_or_default(),
                }
            }
            "message" => {
                let start = bom + d.save().pos();
                row.message = projection
                    .message(&mut d, bytes)?
                    .then(|| start..bom + d.save().pos());
            }
            _ => d.skip_value()?,
        }
        if !d.object_entry_sep()? {
            break;
        }
    }
    d.end_object()?;
    d.end()?;
    Ok(row)
}

/// Inactive branches, context edits and resets apply to both session readers.
fn active_messages(
    source: impl Read,
    omp: bool,
    expected: &str,
    mut projection: Projection<'_>,
    active: &dyn Fn() -> bool,
) -> Result<Vec<Record>> {
    let mut reader = BufReader::new(source.take(MAX_EXCERPT_SCAN + 1));
    let mut line = Vec::new();
    let mut total = reader.read_until(b'\n', &mut line)? as u64;
    let first = match header(&line) {
        Some(Header::Slot(_)) if omp => {
            line.clear();
            total += reader.read_until(b'\n', &mut line)? as u64;
            header(&line)
        }
        _ if matches!(projection, Projection::User { shared: true, .. }) => None,
        other => other,
    };
    ensure!(
        total <= MAX_EXCERPT_SCAN,
        "session exceeds the preview size limit"
    );
    let Some(Header::Session {
        id, version, cwd, ..
    }) = first
    else {
        anyhow::bail!("invalid session header or unsupported version");
    };
    ensure!(expected == id, "session identity changed");
    if let Projection::User { cwd: project, .. } = &mut projection {
        **project = cwd.into_owned();
    }
    let mut entries: Vec<Entry> = Vec::new();
    // Each ID resolves to the closest retained ancestor (one-based, zero
    // means root). A usage update or generated summary may still be the
    // selected leaf or a future parent without occupying a full Entry.
    let mut positions = HashMap::<Box<str>, usize>::new();
    let mut latest = 0;
    let mut leaf = None;
    let mut last_self_selected = 0;
    loop {
        ensure!(active(), "session scan cancelled");
        line.clear();
        let count = reader.read_until(b'\n', &mut line)? as u64;
        total += count;
        ensure!(
            total <= MAX_EXCERPT_SCAN,
            "Pi session exceeds the preview size limit"
        );
        if count == 0 {
            break;
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        ensure!(
            crate::json::within_tree_limit(&line),
            "Pi session entry too complex"
        );
        let row = metadata(&line, &projection)
            .ok()
            .context("invalid Pi session entry")?;
        ensure!(row.kind != "session", "multiple Pi sessions in one log");
        let id = row.id.as_ref();
        let parent = if version == 1 {
            latest
        } else {
            match row.parent {
                Some(None) => 0,
                Some(Some(parent)) => *positions
                    .get(parent.as_ref())
                    .context("missing Pi session parent entry")?,
                _ => anyhow::bail!("invalid Pi session parent entry"),
            }
        };
        let content = match (row.kind.as_ref(), row.message) {
            ("message", Some(range)) => {
                Some(Content::Message {
                    id: id.to_owned(),
                    // Both offsets and lengths are bounded by MAX_EXCERPT_SCAN.
                    record: Record {
                        start: (total - count) as u32 + range.start as u32,
                        len: range.len() as u32,
                        digest: fingerprint(&line[range]),
                    },
                })
            }
            ("context_edit", _) => Some(Content::Edit(row.target.into_owned())),
            ("reset_boundary", _) if omp => Some(Content::Reset),
            _ => None,
        };
        leaf = if omp {
            row.leaf.map(|id| id.map(Cow::into_owned))
        } else {
            None
        };
        latest = if let Some(content) = content {
            entries.push(Entry { parent, content });
            entries.len()
        } else {
            parent
        };
        if version != 1 {
            ensure!(
                !id.is_empty() && positions.insert(id.into(), latest).is_none(),
                "invalid or duplicate Pi session entry ID"
            );
        } else if leaf.is_none() || leaf.as_ref().and_then(|id| id.as_deref()) == Some(id) {
            last_self_selected = latest;
        }
    }

    let mut edited = HashSet::new();
    let mut messages = Vec::new();
    let mut current = match leaf.as_ref() {
        Some(None) => 0,
        Some(Some(_)) if version == 1 => last_self_selected,
        Some(Some(id)) => *positions
            .get(id.as_str())
            .context("missing active Pi session entry")?,
        None => latest,
    };
    drop(positions);
    while current != 0 {
        ensure!(active(), "session scan cancelled");
        // Parents always precede their children. Release abandoned branches
        // as we walk back instead of retaining duplicates of selected rows.
        entries.truncate(current);
        let entry = entries.pop().expect("retained Pi session entry");
        match entry.content {
            Content::Edit(target) => {
                edited.insert(target);
            }
            Content::Message { id, record } if !edited.contains(&id) => messages.push(record),
            Content::Reset => break,
            _ => (),
        }
        current = entry.parent;
    }
    messages.reverse();
    Ok(messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn read_excerpt(source: impl Read + Seek, omp: bool, expected: &str) -> Result<Vec<String>> {
        Ok(user_messages(source, omp, false, expected, &|| true)?.1)
    }

    #[test]
    fn discovery_and_projection_agree_on_header_identity() -> Result<()> {
        let raw = br#"{"extra":[1,{"id":"internal"}],"ty\u0070e":"session","i\u0064":"a\u002db","cwd":"/work","version":3}"#;
        let line = [b"\xef\xbb\xbf".as_slice(), raw, b"\r\n"].concat();
        let row = read_header(line.as_slice(), false, false, false)?.unwrap();
        assert_eq!(row.0, "a-b");
        assert!(read_excerpt(Cursor::new(line), false, "a-b")?.is_empty());
        for bad in [
            r#"{"type":"session","id":"other","i\u0064":"a-b","cwd":"/work"}"#,
            r#"{"type":"session","id":"a-b","cwd":"/work","version":null}"#,
            r#"{"type":"session","id":"a-b","cwd":"/work","version":4}"#,
            r#"{"type":"session","id":"a-b","cwd":""}"#,
            r#"{"type":"session","id":"a-b","cwd":"/work"} trailing"#,
        ] {
            assert!(read_header(bad.as_bytes(), false, false, false)?.is_none());
            assert!(read_excerpt(Cursor::new(bad), false, "a-b").is_err());
        }
        Ok(())
    }

    #[test]
    fn branch_offsets_follow_escaped_keys_and_explicit_roots() -> Result<()> {
        let header = r#"{"type":"session","version":3,"id":"one","cwd":"/work"}"#;
        let start = r#"{"mess\u0061ge" :  {"role":"user","content":"初始记录"},"type":"message","id":"a","parentId": null}"#;
        let end = r#"{"parentId":"\u0061","id":"b","type":"message","message":{"role":"assistant","content":"end"},"activeLeafId":"b"}"#;
        let log = format!("{header}\r\n\u{feff}{start}\r\n\r\n{end}");
        let mut contents = Vec::new();
        visit_branch(
            std::io::Cursor::new(log.as_bytes()),
            true,
            "one",
            Projection::Conversation,
            &|| true,
            |message| {
                contents.push(string(message, "/content").to_owned());
                Ok(true)
            },
        )?;
        assert_eq!(contents, ["初始记录", "end"]);
        let missing = log.replace(r#","parentId": null"#, "");
        assert!(read_excerpt(Cursor::new(missing), true, "one").is_err());
        let escaped = log.replace(r#""user""#, r#""\u0075ser""#);
        assert_eq!(
            read_excerpt(Cursor::new(escaped), true, "one")?,
            ["初始记录"]
        );
        let cleared = log.replace(r#""activeLeafId":"b""#, r#""activeLeafId":null"#);
        assert!(read_excerpt(Cursor::new(cleared), true, "one")?.is_empty());
        Ok(())
    }

    #[test]
    fn role_and_branch_identity_are_unambiguous_for_both_readers() -> Result<()> {
        let header = r#"{"type":"session","id":"one","version":3,"cwd":"/work"}"#;
        let root = r#"{"type":"message","id":"a","parentId":null,"message":{"role":{"role":"user"},"content":"extension"}}"#;
        let child = r#"{"type":"message","id":"b","parentId":"a","message":{"r\u006fle":"user","content":"original"}}"#;
        let log = format!("{header}\n{root}\n{child}");
        assert_eq!(read_excerpt(Cursor::new(&log), false, "one")?, ["original"]);
        for invalid in [
            child.replace(r#""r\u006fle""#, r#""role":"toolResult","r\u006fle""#),
            child.replace(r#""parentId""#, r#""parent\u0049d":null,"parentId""#),
            child.replace(r#""message":{"#, r#""mess\u0061ge":{},"message":{"#),
        ] {
            let mut cwd = String::new();
            for projection in [
                Projection::User {
                    cwd: &mut cwd,
                    shared: false,
                },
                Projection::Conversation,
            ] {
                let log = format!("{header}\n{root}\n{invalid}");
                assert!(
                    visit_branch(Cursor::new(log), false, "one", projection, &|| true, |_| {
                        panic!("ambiguous log reached the reader")
                    })
                    .is_err()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn selected_rows_are_verified_before_projection() -> Result<()> {
        use std::{
            fs::File,
            io::{SeekFrom, Write},
        };
        let temp = tempfile::NamedTempFile::new()?;
        let mut writer = temp.reopen()?;
        writeln!(
            writer,
            r#"{{"type":"session","version":3,"id":"one","cwd":"/work"}}"#
        )?;
        writeln!(
            writer,
            r#"{{"type":"message","id":"a","parentId":null,"message":{{"content":"start"}}}}"#
        )?;
        writeln!(
            writer,
            "{}",
            nextjson::json!({"type":"message","id":"unused","parentId":"a","message":{"content":"x".repeat(128 * 1024)}})
        )?;
        let offset = writer.stream_position()?;
        let last = r#"{"type":"message","id":"b","parentId":"a","message":{"content":"right"}}"#;
        write!(writer, "{last}")?;
        let mut values = Vec::new();
        let result = visit_branch(
            File::open(temp.path())?,
            false,
            "one",
            Projection::Conversation,
            &|| true,
            |row| {
                values.push(string(row, "/content").to_owned());
                writer.seek(SeekFrom::Start(offset))?;
                write!(writer, "{}", last.replace("right", "wrong"))?;
                Ok(true)
            },
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("changed while reading")
        );
        assert_eq!(values, ["start"]);
        Ok(())
    }

    #[test]
    fn reads_only_original_user_messages_on_the_active_branch() -> Result<()> {
        let log = concat!(
            "{\"type\":\"session\",\"version\":3,\"id\":\"pi-session\",\"cwd\":\"/project\"}\n",
            "{\"type\":\"message\",\"id\":\"first\",\"parentId\":null,\"message\":{\"role\":\"user\",\"content\":\"Keep this first message\"}}\n",
            "{\"type\":\"message\",\"id\":\"abandoned\",\"parentId\":\"first\",\"message\":{\"role\":\"user\",\"content\":\"Abandoned branch\"}}\n",
            "{\"type\":\"branch_summary\",\"id\":\"summary\",\"parentId\":\"first\",\"summary\":\"Generated summary\"}\n",
            "{\"type\":\"message\",\"id\":\"original\",\"parentId\":\"summary\",\"message\":{\"role\":\"user\",\"content\":\"Edited prompt\"}}\n",
            "{\"type\":\"context_edit\",\"id\":\"edit\",\"parentId\":\"original\",\"targetId\":\"original\",\"replacement\":{\"content\":\"Replacement\"}}\n",
            "{\"type\":\"message\",\"id\":\"last\",\"parentId\":\"edit\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"Keep this last message\"},{\"type\":\"image\",\"data\":\"abc\"}]}}\n",
            "{\"type\":\"message\",\"id\":\"reply\",\"parentId\":\"last\",\"message\":{\"role\":\"assistant\",\"content\":\"Assistant reply\"}}\n",
        );
        assert_eq!(
            read_excerpt(Cursor::new(log), false, "pi-session")?,
            ["Keep this first message", "Keep this last message"]
        );
        Ok(())
    }

    #[test]
    fn ignored_rows_preserve_branch_identity_and_empty_selections() -> Result<()> {
        let log = concat!(
            "{\"type\":\"session\",\"version\":3,\"id\":\"test\",\"cwd\":\"/work\"}\n",
            "{\"type\":\"usage\",\"id\":\"root\",\"parentId\":null}\n",
            "{\"type\":\"message\",\"id\":\"a\",\"parentId\":\"root\",\"message\":{\"role\":\"user\",\"content\":\"A\"}}\n",
            "{\"type\":\"usage\",\"id\":\"u\",\"parentId\":\"a\"}\n",
            "{\"type\":\"message\",\"id\":\"b\",\"parentId\":\"root\",\"message\":{\"role\":\"user\",\"content\":\"B\"}}\n",
            "{\"type\":\"usage\",\"id\":\"v\",\"parentId\":\"u\"}\n",
        );
        assert_eq!(read_excerpt(Cursor::new(log), false, "test")?, ["A"]);
        let select = |leaf: &str| {
            let end =
                nextjson::json!({"type":"usage","id":"last","parentId":"b","activeLeafId":leaf});
            read_excerpt(Cursor::new(format!("{log}{end}\n")), true, "test")
        };
        assert_eq!(select("v")?, ["A"]);
        assert_eq!(select("last")?, ["B"]);
        assert!(select("root")?.is_empty());
        assert!(select("missing").is_err());
        let duplicate = format!("{log}{{\"type\":\"usage\",\"id\":\"u\",\"parentId\":null}}\n");
        assert!(read_excerpt(Cursor::new(duplicate), false, "test").is_err());
        Ok(())
    }

    #[test]
    fn reads_legacy_linear_sessions() -> Result<()> {
        let log = concat!(
            "{\"type\":\"session\",\"id\":\"legacy-session\",\"cwd\":\"/project\"}\n",
            "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"First user prompt\"}}\n",
            "{\"type\":\"message\",\"message\":{\"role\":\"hookMessage\",\"content\":\"Extension output\"}}\n",
            "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"Second user prompt\"}}\n",
        );
        assert_eq!(
            read_excerpt(Cursor::new(log), false, "legacy-session")?,
            ["First user prompt", "Second user prompt"]
        );
        Ok(())
    }

    #[test]
    fn reads_omp_title_slot_and_replays_the_selected_leaf() -> Result<()> {
        let log = concat!(
            "{\"type\":\"title\",\"v\":1,\"title\":\"Project review\",\"updatedAt\":\"\",\"pad\":\"\"}\n",
            "{\"type\":\"session\",\"version\":3,\"id\":\"omp-session\",\"cwd\":\"/project\"}\n",
            "{\"type\":\"message\",\"id\":\"old\",\"parentId\":null,\"message\":{\"role\":\"user\",\"content\":\"Cleared input\"}}\n",
            "{\"type\":\"reset_boundary\",\"id\":\"reset\",\"parentId\":\"old\"}\n",
            "{\"type\":\"message\",\"id\":\"active\",\"parentId\":\"reset\",\"message\":{\"role\":\"user\",\"content\":\"Verify the workspace\"}}\n",
            "{\"type\":\"message\",\"id\":\"hidden\",\"parentId\":\"reset\",\"message\":{\"role\":\"user\",\"content\":\"Unused branch\"}}\n",
            "{\"type\":\"model_usage\",\"id\":\"usage\",\"parentId\":\"hidden\",\"activeLeafId\":\"active\"}\n",
        );
        assert!(read_header(log.as_bytes(), false, false, true)?.is_none());
        let (id, cwd, title) = read_header(log.as_bytes(), true, true, true)?.unwrap();
        assert_eq!(
            (id.as_str(), cwd.as_str(), title.as_str()),
            ("omp-session", "/project", "Project review")
        );
        assert_eq!(
            read_excerpt(Cursor::new(log), true, "omp-session")?,
            ["Verify the workspace"]
        );

        let legacy = concat!(
            "{\"type\":\"session\",\"id\":\"legacy\",\"cwd\":\"/work\",\"title\":\"Original title\"}\n",
            "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"First turn\"}}\n",
            "{\"type\":\"title_change\",\"title\":\"Revised title\"}\n",
        );
        assert!(read_header(legacy.as_bytes(), true, true, true)?.is_none());
        assert_eq!(
            read_header(legacy.as_bytes(), true, false, true)?
                .unwrap()
                .2,
            "Revised title"
        );
        assert_eq!(
            read_excerpt(Cursor::new(legacy), true, "legacy")?,
            ["First turn"]
        );
        Ok(())
    }
}
