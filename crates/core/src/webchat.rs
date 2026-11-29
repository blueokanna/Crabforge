use anyhow::{Context, Result, bail, ensure};
use courierust::{
    courierust_client::{Client, ClientConfig},
    courierust_http::Method,
};
use futures_util::{Stream, StreamExt, pin_mut};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use std::{
    fs::File,
    path::Path,
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    time::{Instant, sleep, timeout, timeout_at},
};
use url::Url;

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Site {
        DeepSeek => "deepseek",
        ChatGLM => "chatglm",
        Perplexity => "perplexity",
    }
}

impl Site {
    pub fn model(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek-web",
            Self::ChatGLM => "chatglm-web",
            Self::Perplexity => "perplexity-web",
        }
    }
    pub fn url(self) -> &'static str {
        match self {
            Self::DeepSeek => "https://chat.deepseek.com/",
            Self::ChatGLM => "https://chatglm.cn/",
            Self::Perplexity => "https://www.perplexity.ai/",
        }
    }
    fn reply(self) -> &'static str {
        match self {
            Self::DeepSeek => ".ds-assistant-message-main-content",
            Self::ChatGLM => ".assistant-message-item .part-bubble > .markdown-body",
            Self::Perplexity => concat!(
                "main [data-workflow-items-first]:not([data-workflow-entry]):has(> [data-workflow-items] [data-renderer=lm]), ",
                "main [data-workflow-final-text]:has(> [data-workflow-items] [data-renderer=lm])"
            ),
        }
    }
    // These selectors require a finished turn in a fresh conversation. Text that
    // has merely stopped growing can still be waiting for another token.
    fn finished(self) -> &'static str {
        match self {
            Self::DeepSeek => {
                concat!(
                    ".ds-message:has(+ .ds-flex [role=button]) .ds-assistant-message-main-content, ",
                    ".ds-message:has(> :last-child [role=button]) .ds-assistant-message-main-content"
                )
            }
            Self::ChatGLM => {
                "body:has(.send-button--disabled):not(:has(.send-button--stop)) .assistant-message-item .part-bubble > .markdown-body"
            }
            Self::Perplexity => {
                "[data-workflow-final-text]:has(> [data-workflow-items] + [data-workflow-text-footer])"
            }
        }
    }

    fn composer(self) -> &'static str {
        match self {
            Self::DeepSeek => "textarea[placeholder]",
            Self::ChatGLM => "textarea.el-textarea__inner",
            Self::Perplexity => "main [role=textbox][contenteditable=true][data-lexical-editor]",
        }
    }
}

const ELEMENT: &str = "element-6066-11e4-a52e-4f735466cecf";
const MAX_REPLY: usize = 2 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::*;
    use crabforge_test_support::server::{Router, get};

    #[tokio::test]
    #[ignore = "requires installed Chrome and a matching ChromeDriver"]
    async fn browser_reads_session_headers_only_from_a_listed_origin() -> Result<()> {
        use crate::{config, service::Service};
        let page = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let origin = format!("http://{}", page.local_addr()?);
        let web = Router::new().route(
            "/",
            get(|_| async {
                (
                    [("content-type", "text/html")],
                    "<!doctype html><title>Crabforge CORS test</title>",
                )
            }),
        );
        let task =
            tokio::spawn(async move { crabforge_test_support::server::serve(page, web).await });
        let root = tempfile::tempdir()?;
        let settings =
            nextjson::to_string(&json!({"listen":"127.0.0.1:0", "cors_origins":[origin]}))
                .map_err(anyhow::Error::msg)?;
        config::save(root.path(), &config::snapshot(root.path())?, &settings)?;
        let allowed = Service::start(root.path()).await?;
        let other = tempfile::tempdir()?;
        config::save(
            other.path(),
            &config::snapshot(other.path())?,
            r#"{"listen":"127.0.0.1:0"}"#,
        )?;
        let denied = Service::start(other.path()).await?;
        let browser = Browser::open(root.path(), Site::DeepSeek).await?;
        browser.navigate(&origin).await?;
        for (svc, key, expected) in [
            (
                &allowed,
                config::token(root.path())?,
                json!([200, "browser-turn"]),
            ),
            (&allowed, "invalid".into(), json!([401, null])),
            (&denied, config::token(other.path())?, json!("blocked")),
        ] {
            let script = "const [url,key,done]=arguments; fetch(url,{headers:{Authorization:'Bearer '+key,'X-Crabforge-Session':'browser-turn'}}).then(r=>done([r.status,r.headers.get('X-Crabforge-Session')])).catch(()=>done('blocked'))";
            let result = browser.command(Method::POST, "/execute/async", Some(json!({"script":script,"args":[format!("http://{}/agent/pi/v1/models",svc.addr),key]}))).await?;
            assert_eq!(result, expected);
        }
        browser.close().await;
        denied.stop().await;
        allowed.stop().await;
        task.abort();
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires installed Chrome and a matching ChromeDriver"]
    async fn browser_submits_text_and_waits_for_the_completed_turn() -> Result<()> {
        const DEEPSEEK: &str = r#"<!doctype html><textarea placeholder="Message"></textarea><main></main><script>
        const input=document.querySelector('textarea');input.onkeydown=e=>{if(e.key!=='Enter')return;e.preventDefault();const main=document.querySelector('main');
        main.innerHTML='<section><div class="ds-message"><div class="ds-assistant-message-main-content">Partial</div></div></section>';
        setTimeout(()=>{main.querySelector('.ds-assistant-message-main-content').textContent=input.value;main.querySelector('section').insertAdjacentHTML('beforeend','<div class="ds-flex"><div role="button">Copy</div></div>')},700)};
        </script>"#;
        const CHATGLM: &str = r#"<!doctype html><textarea class="el-textarea__inner"></textarea><main></main><script>
        const input = document.querySelector('textarea');
        input.onkeydown = e => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            const main = document.querySelector('main');
            main.innerHTML = '<section class="assistant-message-item"><div class="thinking-step"><p class="markdown-body">Thinking</p></div></section><button class="send-button--stop">Stop</button>';
            setTimeout(() => main.querySelector('section').insertAdjacentHTML('beforeend', '<div class="part-bubble"><p class="markdown-body">Answer</p></div>'), 1000);
            setTimeout(() => {
                main.querySelector('.part-bubble .markdown-body').textContent += ': ' + input.value;
                main.querySelector('button').className = 'send-button--disabled';
            }, 2800);
        };
        </script>"#;
        const PERPLEXITY: &str = r#"<!doctype html><main><div role="textbox" contenteditable="true" data-lexical-editor="true"></div></main><script>
        const input = document.querySelector('[role=textbox]');
        input.onkeydown = e => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            document.querySelector('main').insertAdjacentHTML('beforeend', '<section data-workflow-items-first data-workflow-entry="0"><div data-workflow-items="populated"><p data-renderer="lm">User prompt</p></div></section>');
            const answer = document.createElement('section');
            answer.setAttribute('data-workflow-items-first', '');
            answer.innerHTML = '<div data-workflow-items="populated"><p data-renderer="lm">The answer</p></div>';
            document.querySelector('main').append(answer);
            setTimeout(() => {
                answer.querySelector('p').textContent += ': ' + input.innerText;
                answer.firstElementChild.insertAdjacentHTML('beforeend', '<p data-renderer="lm">Second paragraph</p>');
                answer.setAttribute('data-workflow-final-text', '');
                answer.insertAdjacentHTML('beforeend', '<div data-workflow-text-footer></div>');
            }, 1800);
        };
        </script>"#;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/", listener.local_addr()?);
        let app = Router::new()
            .route(
                "/",
                get(|_| async { ([("content-type", "text/html")], DEEPSEEK) }),
            )
            .route(
                "/chatglm",
                get(|_| async { ([("content-type", "text/html")], CHATGLM) }),
            )
            .route(
                "/perplexity",
                get(|_| async { ([("content-type", "text/html")], PERPLEXITY) }),
            );
        let server =
            tokio::spawn(async move { crabforge_test_support::server::serve(listener, app).await });
        let root = tempfile::tempdir()?;
        let browser = Browser::open(root.path(), Site::DeepSeek).await?;
        let answer = browser.submit(&url, "line one\n第二行").await;
        browser.close().await;
        assert_eq!(answer?, "line one 第二行");
        let browser = Browser::open(root.path(), Site::ChatGLM).await?;
        {
            let expected = browser
                .send_prompt(&format!("{url}chatglm"), "第二行")
                .await?;
            let replies = browser.reply(expected, true);
            pin_mut!(replies);
            assert_eq!(replies.next().await.transpose()?.as_deref(), Some("Answer"));
            assert_eq!(
                replies.next().await.transpose()?.as_deref(),
                Some(": 第二行")
            );
            assert!(replies.next().await.is_none());
        }
        browser.close().await;
        let browser = Browser::open(root.path(), Site::Perplexity).await?;
        let expected = browser
            .send_prompt(&format!("{url}perplexity"), "第二行")
            .await?;
        let replies = browser.reply(expected, true);
        pin_mut!(replies);
        assert_eq!(
            replies.next().await.transpose()?.as_deref(),
            Some("The answer")
        );
        assert_eq!(
            replies.next().await.transpose()?.as_deref(),
            Some(": 第二行\n\nSecond paragraph")
        );
        assert!(replies.next().await.is_none());
        server.abort();
        let _ = server.await;
        Ok(())
    }
}

// The child driver accepts only local connections. Its one visible browser
// gets a site-specific profile and never opens the user's existing browser.
pub struct Browser {
    driver: Option<(Child, File)>,
    session: String,
    client: Client,
    site: Site,
}

async fn wire(client: &Client, method: Method, url: &str, body: Option<Value>) -> Result<Value> {
    let client = client.clone();
    let url = url.to_owned();
    timeout(
        Duration::from_secs(30),
        tokio::task::spawn_blocking(move || {
            let mut req = client.request(&url, method);
            if let Some(body) = body {
                req = req
                    .header("content-type", "application/json")
                    .body(nextjson::to_vec(&body).map_err(anyhow::Error::msg)?);
            }
            let response = req.send().context("browser driver is unavailable")?;
            let bytes = response.body.collect_limited(MAX_REPLY)?;
            let reply: Value = nextjson::from_slice(&bytes).map_err(anyhow::Error::msg)?;
            let value = reply
                .into_object()
                .and_then(|mut obj| obj.remove("value"))
                .unwrap_or(Value::Null);
            ensure!(
                response.status.is_success(),
                "WebDriver HTTP {} ({})",
                response.status.as_u16(),
                value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("command failed")
            );
            Ok(value)
        }),
    )
    .await
    .context("browser command timed out")??
}

impl Browser {
    pub async fn open(root: &Path, site: Site) -> Result<Self> {
        ensure!(
            !cfg!(target_os = "android"),
            "browser profiles require a desktop gateway"
        );
        let profile = root.join("web-profiles").join(site.model());
        std::fs::create_dir_all(&profile)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(profile.join("crabforge.lock"))?;
        lock.try_lock()
            .context("this web chat profile is already in use")?;
        let executable =
            std::env::var_os("CRABFORGE_CHROMEDRIVER").unwrap_or_else(|| "chromedriver".into());
        let mut driver = Command::new(executable)
            .arg("--port=0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("start ChromeDriver (install it on PATH or set CRABFORGE_CHROMEDRIVER)")?;
        let mut lines =
            BufReader::new(driver.stdout.take().context("missing driver output")?).lines();
        let port = timeout(Duration::from_secs(10), async {
            while let Some(line) = lines.next_line().await? {
                if let Some(n) = line
                    .split_once("was started successfully on port ")
                    .and_then(|(_, s)| s.trim_end_matches('.').parse::<u16>().ok())
                {
                    return Ok(n);
                }
            }
            bail!("ChromeDriver exited before listening")
        })
        .await
        .context("ChromeDriver startup timed out")??;
        let client = Client::with_config(ClientConfig {
            max_body: MAX_REPLY,
            max_redirects: 0,
            read_timeout: Some(Duration::from_secs(30)),
            connect_timeout: Some(Duration::from_secs(5)),
            ..Default::default()
        });
        let url = format!("http://127.0.0.1:{port}/session");
        let flags = vec![
            format!(
                "--user-data-dir={}",
                std::path::absolute(profile)?.display()
            ),
            "--no-first-run".into(),
            "--no-default-browser-check".into(),
        ];
        let capabilities = json!({"capabilities":{"alwaysMatch":{"browserName":"chrome","goog:chromeOptions":{"args":flags},"pageLoadStrategy":"eager"}}});
        let value = wire(&client, Method::POST, &url, Some(capabilities)).await?;
        let id = value
            .get("sessionId")
            .and_then(Value::as_str)
            .context("missing browser session id")?;
        let browser = Self {
            driver: Some((driver, lock)),
            client,
            session: format!("{url}/{id}"),
            site,
        };
        Ok(browser)
    }

    async fn command(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        wire(
            &self.client,
            method,
            &format!("{}{path}", self.session),
            body,
        )
        .await
    }
    async fn navigate(&self, url: &str) -> Result<()> {
        self.command(Method::POST, "/url", Some(json!({"url":url})))
            .await?;
        Ok(())
    }
    pub async fn visit(&self) -> Result<()> {
        self.navigate(self.site.url()).await
    }

    pub async fn verify_login(&self) -> Result<()> {
        self.navigate(self.site.url()).await?;
        self.composer(&Url::parse(self.site.url())?).await?;
        Ok(())
    }

    async fn elements(&self, css: &str) -> Result<Vec<String>> {
        let values = self
            .command(
                Method::POST,
                "/elements",
                Some(json!({"using":"css selector","value":css})),
            )
            .await?;
        values
            .as_array()
            .context("invalid element list")?
            .iter()
            .map(|e| {
                e.get(ELEMENT)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .context("invalid element reference")
            })
            .collect()
    }
    async fn composer(&self, expected: &Url) -> Result<String> {
        const STATE: &str = r#"
            const [origin, selector, site] = arguments;
            if (location.origin !== origin) return {signedOut: true};
            const signIn = site === 'perplexity' ? 'nav button' : 'button';
            const signedOut = /^\/(sign[_-]?in|login)\/?$/.test(location.pathname) ||
                (site !== 'deepseek' && Array.from(document.querySelectorAll(signIn)).some((button) =>
                    button.getClientRects().length && /^(登录|登入|sign in|log in)$/i.test(button.innerText.trim())));
            return {signedOut, input: Array.from(document.querySelectorAll(selector)).find(
                element => element.getClientRects().length && !element.disabled) ?? null};
        "#;
        timeout(Duration::from_secs(12), async {
            loop {
                let state = self.command(Method::POST, "/execute/sync", Some(json!({
                    "script": STATE, "args": [expected.origin().ascii_serialization(), self.site.composer(), self.site.model().trim_end_matches("-web")]
                }))).await?;
                ensure!(state.get("signedOut").and_then(Value::as_bool) == Some(false),
                    "sign in to the web provider in its Crabforge browser profile");
                if let Some(el) = state.get("input").and_then(|el| el.get(ELEMENT)).and_then(Value::as_str) {
                    return Ok(el.to_owned());
                }
                sleep(Duration::from_millis(250)).await;
            }
        })
        .await
        .context(
            "composer unavailable; sign in to the web provider or check its current layout",
        )?
    }

    async fn send_prompt(&self, url: &str, prompt: &str) -> Result<Url> {
        self.navigate(url).await?;
        let expected = Url::parse(url)?;
        let input = self.composer(&expected).await?;
        ensure!(
            self.elements(self.site.reply()).await?.is_empty(),
            "web provider did not open a new conversation"
        );
        self.command(
            Method::POST,
            &format!("/element/{input}/click"),
            Some(json!({})),
        )
        .await?;
        const INSERT: &str = r#"
            const [origin, input, text] = arguments;
            if (location.origin !== origin || document.activeElement !== input) return false;
            if (input.isContentEditable) {
                const selection = getSelection();
                selection.selectAllChildren(input);
            } else {
                input.select();
            }
            return document.execCommand('insertText', false, text);
        "#;
        let inserted = self
            .command(
                Method::POST,
                "/execute/sync",
                Some(json!({
                    "script": INSERT,
                    "args": [expected.origin().ascii_serialization(), {(ELEMENT): &input}, prompt],
                })),
            )
            .await?;
        ensure!(
            inserted.as_bool() == Some(true),
            "could not enter the prompt in the web provider's composer"
        );
        self.command(
            Method::POST,
            &format!("/element/{input}/value"),
            Some(json!({"text":"\u{e007}"})),
        )
        .await?;
        Ok(expected)
    }

    fn reply(&self, expected: Url, incremental: bool) -> impl Stream<Item = Result<String>> {
        // Read the text and completion signal in the same document snapshot. A
        // separate WebDriver element request can race a streaming DOM update.
        const SNAPSHOT: &str = r#"
            const [origin, reply, finished, fragmented] = arguments;
            if (location.origin !== origin) return null;
            const answer = Array.from(document.querySelectorAll(reply)).at(-1);
            const text = fragmented && answer
                ? Array.from(answer.querySelectorAll(':scope > [data-workflow-items] [data-renderer=lm]'), element => element.innerText.trim())
                    .filter(Boolean).join('\n\n')
                : answer?.innerText ?? '';
            return {
                text,
                finished: !!answer?.matches(finished),
            };
        "#;
        async_stream::try_stream! {
            let deadline = Instant::now() + Duration::from_secs(180);
            let mut text = ReplyText::default();
            loop {
                let snapshot = timeout_at(deadline, self.command(
                    Method::POST, "/execute/sync",
                    Some(json!({"script":SNAPSHOT,"args":[expected.origin().ascii_serialization(), self.site.reply(), self.site.finished(), self.site == Site::Perplexity]})),
                )).await.context("no completed web chat reply within 180 seconds")??;
                let reply = snapshot.get("text").and_then(Value::as_str).map(str::trim)
                    .context("web chat redirected; open its sign-in window")?;
                let finished = snapshot.get("finished").and_then(Value::as_bool) == Some(true);
                if self.site == Site::Perplexity && reply == "Sign up and repeat your request." {
                    Err(anyhow::anyhow!("Perplexity requires a signed-in profile"))?;
                }
                if incremental || finished {
                    let delta = text.update(reply, finished)?;
                    if !delta.is_empty() {
                        yield delta.to_owned();
                    }
                }
                if finished && !reply.is_empty() { break; }
                sleep(Duration::from_millis(400)).await;
            }
        }
    }

    async fn submit(&self, url: &str, prompt: &str) -> Result<String> {
        let expected = self.send_prompt(url, prompt).await?;
        let replies = self.reply(expected, false);
        pin_mut!(replies);
        replies.next().await.context("web chat produced no reply")?
    }

    pub async fn close(mut self) {
        if let Some(driver) = self.driver.take() {
            close_driver(self.client.clone(), self.session.clone(), driver).await;
        }
    }
}

#[derive(Default)]
struct ReplyText {
    previous: String,
    sent: String,
}

impl ReplyText {
    fn update(&mut self, reply: &str, finished: bool) -> Result<&str> {
        ensure!(
            reply.len() <= MAX_REPLY,
            "web chat reply exceeded its size limit"
        );
        ensure!(
            reply.starts_with(&self.sent),
            "web chat rewrote text it already streamed"
        );
        // Markdown renderers may replace the newest fragment. Confirm the
        // shared prefix on consecutive reads before exposing it as SSE.
        let confirmed = if finished {
            reply.len()
        } else {
            reply
                .chars()
                .zip(self.previous.chars())
                .take_while(|(a, b)| a == b)
                .map(|(ch, _)| ch.len_utf8())
                .sum()
        };
        let start = self.sent.len();
        self.sent.push_str(&reply[start..confirmed]);
        self.previous.clear();
        self.previous.push_str(reply);
        Ok(&self.sent[start..])
    }
}

async fn close_driver(client: Client, session: String, (mut driver, _lock): (Child, File)) {
    let _ = timeout(
        Duration::from_secs(5),
        wire(&client, Method::DELETE, &session, None),
    )
    .await;
    let _ = driver.kill().await;
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(driver) = self.driver.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(close_driver(
                self.client.clone(),
                self.session.clone(),
                driver,
            ));
        }
    }
}

#[derive(NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct ChatRequest {
    model: String,
    messages: Vec<Message>,
    #[njson(default)]
    stream: bool,
    #[njson(rename = "stream_options")]
    _stream_options: Option<StreamOptions>,
}

#[derive(NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct StreamOptions {
    #[njson(rename = "include_usage")]
    _include_usage: Option<bool>,
}
#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Message {
    role: String,
    content: String,
}

pub struct WebPrompt {
    prompt: String,
    model: String,
    stream: bool,
}
impl WebPrompt {
    pub fn parse(body: &[u8]) -> Result<Self> {
        let request: ChatRequest = nextjson::from_slice(body)
            .map_err(anyhow::Error::msg)
            .context("web chat accepts text messages and the stream flag")?;
        ensure!(
            !request.messages.is_empty()
                && request.messages.last().is_some_and(|m| m.role == "user"),
            "web chat expects a final user message"
        );
        ensure!(
            request.messages.iter().all(|m| matches!(
                m.role.as_str(),
                "user" | "assistant" | "system" | "developer"
            )),
            "unsupported web chat role"
        );
        let prompt = if request.messages.len() == 1 {
            request.messages.into_iter().next().unwrap().content
        } else {
            format!(
                "Continue this conversation and answer the last user message.\n{}",
                nextjson::to_string(&request.messages).map_err(anyhow::Error::msg)?
            )
        };
        ensure!(
            !prompt.trim().is_empty() && prompt.len() <= 128 * 1024,
            "web chat prompt must be 1 to 131072 bytes"
        );
        Ok(Self {
            prompt,
            model: request.model,
            stream: request.stream,
        })
    }
    pub async fn answer(
        self,
        root: &Path,
        site: Site,
        permit: std::sync::Arc<tokio::sync::OwnedSemaphorePermit>,
    ) -> Result<axum_core::response::Response> {
        use axum_core::response::IntoResponse;
        let browser = Browser::open(root, site).await?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
        let reply = Completion {
            id: format!("chatcmpl-web-{}", now.as_nanos()),
            created: now.as_secs(),
            model: self.model,
        };
        if self.stream {
            let expected = browser.send_prompt(site.url(), &self.prompt).await?;
            let stream = async_stream::try_stream! {
                let _permit = permit;
                let mut first = true;
                let failure = {
                    let messages = browser.reply(expected, true);
                    pin_mut!(messages);
                    loop {
                        let delta = match messages.next().await {
                            Some(Ok(delta)) => delta,
                            Some(Err(error)) => break Some(error),
                            None => break None,
                        };
                        let chunk = if first {
                            first = false;
                            json!({"role":"assistant","content":delta})
                        } else {
                            json!({"content":delta})
                        };
                        yield reply.chunk(chunk, Value::Null)?;
                    }
                };
                // Release the profile before the client starts its next turn.
                browser.close().await;
                if let Some(error) = failure {
                    let body = nextjson::to_string(&json!({"error":{"message":error.to_string(),"type":"upstream_error"}}))
                        .map_err(anyhow::Error::msg)?;
                    yield format!("data: {body}\n\n");
                    return;
                }
                yield reply.chunk(json!({}), json!("stop"))?;
                yield "data: [DONE]\n\n".to_owned();
            };
            return Ok((
                [("content-type", "text/event-stream")],
                axum_core::body::Body::from_stream(stream.map(|event: Result<String>| event)),
            )
                .into_response());
        }
        let answer = browser.submit(site.url(), &self.prompt).await;
        browser.close().await;
        let text = answer?;
        let body = reply.encode(
            "chat.completion",
            json!([{"index":0,"message":{"role":"assistant","content":text},"finish_reason":"stop"}]),
        )?;
        Ok(([("content-type", "application/json")], body).into_response())
    }
}

struct Completion {
    id: String,
    created: u64,
    model: String,
}

impl Completion {
    fn encode(&self, object: &str, choices: Value) -> Result<String> {
        nextjson::to_string(&json!({"id":self.id,"created":self.created,"model":self.model,"object":object,"choices":choices}))
            .map_err(anyhow::Error::msg)
    }

    fn chunk(&self, delta: Value, finish: Value) -> Result<String> {
        self.encode(
            "chat.completion.chunk",
            json!([{"index":0,"delta":delta,"finish_reason":finish}]),
        )
        .map(|body| format!("data: {body}\n\n"))
    }
}
