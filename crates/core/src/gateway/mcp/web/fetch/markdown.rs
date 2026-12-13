//! Streaming conversion keeps the title and the requested text window, without
//! allocating a DOM or recursing through arbitrary element nesting.
use super::{MAX_URL, Window, fetchable};
use anyhow::{Result, ensure};
use encoding_rs::Encoding;
use html5gum::{DefaultEmitter, Token, Tokenizer};
use tokio_util::sync::CancellationToken;
use url::Url;

pub(super) fn charset(bytes: &[u8]) -> Option<&'static Encoding> {
    for token in Tokenizer::new(&bytes[..bytes.len().min(1024)]).flatten() {
        if let Token::StartTag(tag) = token
            && tag.name == b"meta"
        {
            if let Some(v) = tag.attributes.get(b"charset".as_slice()) {
                return Encoding::for_label(v);
            }
            if let Some(v) = tag.attributes.get(b"content".as_slice()) {
                let value = String::from_utf8_lossy(v).to_ascii_lowercase();
                if let Some((_, label)) = value.split_once("charset=") {
                    return Encoding::for_label(label.trim().as_bytes());
                }
            }
        }
    }
    None
}

struct Writer<'a> {
    window: &'a mut Window,
    space: bool,
    lines: u8,
    tight: bool,
}

impl Writer<'_> {
    fn line(&mut self, n: u8) {
        self.lines = self.lines.max(n);
        self.space = false;
    }
    fn write(&mut self, s: &str, tight: bool) -> Result<()> {
        if self.window.total != 0 {
            match self.lines {
                2 => self.window.push("\n\n")?,
                1 => self.window.push("\n")?,
                _ if self.space && !self.tight => self.window.push(" ")?,
                _ => (),
            }
        }
        self.lines = 0;
        self.space = false;
        self.tight = tight;
        self.window.push(s)
    }
    fn words(&mut self, s: &str) -> Result<()> {
        for part in s.split_inclusive(char::is_whitespace) {
            let word = part.trim_end();
            if !word.is_empty() {
                self.write(word, false)?;
            }
            if word.len() < part.len() {
                self.space = true;
            }
        }
        Ok(())
    }
}

pub(super) fn render(
    html: &str,
    base: &Url,
    window: &mut Window,
    cancel: &CancellationToken,
) -> Result<String> {
    let mut out = Writer {
        window,
        space: false,
        lines: 0,
        tight: false,
    };
    let mut title = String::new();
    let mut in_title = false;
    let mut skip = None;
    let mut pre = false;
    let mut link = None;
    let mut lists: Vec<Option<usize>> = Vec::new();
    let mut emitter = DefaultEmitter::default();
    emitter.naively_switch_states(true);
    for token in Tokenizer::new_with_emitter(html, emitter).flatten() {
        ensure!(!cancel.is_cancelled(), "Request cancelled");
        if let Some(ref hidden) = skip {
            if matches!(token,Token::EndTag(ref t) if &t.name == hidden) {
                skip = None;
            }
            continue;
        }
        match token {
            Token::StartTag(tag) => {
                let attr = |name: &[u8]| {
                    tag.attributes
                        .get(name)
                        .and_then(|s| std::str::from_utf8(s).ok())
                };
                match tag.name.as_slice() {
                    b"title" => in_title = true,
                    b"script" | b"style" | b"noscript" | b"svg" | b"template" | b"iframe"
                    | b"canvas" => {
                        if !tag.self_closing {
                            skip = Some(tag.name);
                        }
                    }
                    b"p" | b"section" | b"article" | b"blockquote" | b"hr" => out.line(2),
                    b"div" | b"br" | b"tr" | b"header" | b"footer" => out.line(1),
                    b"td" | b"th" => out.space = true,
                    [b'h', level @ b'1'..=b'6'] => {
                        out.line(2);
                        out.write(&"######"[..(level - b'0') as usize], false)?;
                        out.space = true;
                    }
                    b"ul" | b"ol" => {
                        ensure!(lists.len() < 256, "Page list nesting too deep");
                        out.line(if lists.is_empty() { 2 } else { 1 });
                        lists.push((tag.name == b"ol").then_some(1));
                    }
                    b"li" => {
                        out.line(1);
                        if let Some(Some(n)) = lists.last_mut() {
                            out.write(&format!("{n}. "), true)?;
                            *n += 1;
                        } else {
                            out.write("- ", true)?;
                        }
                    }
                    b"a" if link.is_none() => {
                        link = attr(b"href")
                            .filter(|v| !v.is_empty() && v.len() <= MAX_URL)
                            .and_then(|href| base.join(href).ok())
                            .filter(|url| url.as_str().len() <= MAX_URL && fetchable(url));
                        if link.is_some() {
                            out.write("[", true)?;
                        }
                    }
                    b"img" => {
                        if let Some(alt) = attr(b"alt") {
                            out.words(alt)?;
                        }
                    }
                    b"pre" => {
                        out.line(2);
                        out.write("```\n", true)?;
                        pre = true;
                    }
                    b"code" if !pre => out.write("`", true)?,
                    _ => (),
                }
            }
            Token::EndTag(tag) => match tag.name.as_slice() {
                b"title" => in_title = false,
                b"p" | b"section" | b"article" | b"blockquote" | [b'h', b'1'..=b'6'] => out.line(2),
                b"div" | b"li" | b"tr" | b"header" | b"footer" => out.line(1),
                b"td" | b"th" => out.space = true,
                b"ul" | b"ol" => {
                    lists.pop();
                    out.line(if lists.is_empty() { 2 } else { 1 });
                }
                b"a" => {
                    if let Some(url) = link.take() {
                        out.space = false;
                        out.write("](", true)?;
                        out.write(&url.as_str().replace('(', "%28").replace(')', "%29"), true)?;
                        out.write(")", false)?;
                    }
                }
                b"pre" if pre => {
                    pre = false;
                    out.write("\n```", false)?;
                    out.line(2);
                }
                b"code" if !pre => {
                    out.space = false;
                    out.write("`", false)?;
                }
                _ => (),
            },
            Token::String(s) => {
                let text = String::from_utf8_lossy(&s);
                if in_title {
                    title.extend(text.chars().take(2048usize.saturating_sub(title.len())));
                } else if pre {
                    out.write(&text, false)?;
                } else {
                    out.words(&text)?;
                }
            }
            _ => (),
        }
    }
    Ok(title.split_whitespace().collect::<Vec<_>>().join(" "))
}
