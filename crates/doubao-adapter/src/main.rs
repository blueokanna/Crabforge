use anyhow::{Context, Result, bail, ensure};
use courierust::{
    courierust_body::Body,
    courierust_client::{Client, ClientConfig, TlsSettings},
    courierust_h1 as h1,
    courierust_http::{HeaderMap, HeaderValue, Method, Response, Version, uri::Url},
    courierust_net,
    courierust_tls::{ClientConfig as TlsConfig, TlsConnector},
};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Read, Write};
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;
use zeroize::Zeroizing;

const API: &str = "https://open.doubao.com/open-apis/agent/v1/sessions";
const INPUT_LIMIT: u64 = 256 * 1024;
const MAX_STREAM: u64 = 8 * 1024 * 1024;
const OUTPUT_LIMIT: usize = 256 * 1024;
const REQUEST_LIMIT: Duration = Duration::from_secs(240);

// Apply the same deadline to every TLS record, even if the server keeps
// sending heartbeats without completing the reply.
struct EventReader {
    socket: Arc<std::net::TcpStream>,
    deadline: std::time::Instant,
}

impl courierust::courierust_io::Read for EventReader {
    fn read(&mut self, buf: &mut [u8]) -> courierust::Result<usize> {
        let remaining = self
            .deadline
            .saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err(courierust::Error::timeout("Doubao event stream expired"));
        }
        self.socket.set_read_timeout(Some(remaining))?;
        courierust::courierust_io::Read::read(&mut self.socket, buf)
    }
}

#[cfg(test)]
impl courierust::courierust_io::Write for EventReader {
    fn write(&mut self, buf: &[u8]) -> courierust::Result<usize> {
        courierust::courierust_io::Write::write(&mut self.socket, buf)
    }
    fn flush(&mut self) -> courierust::Result<()> {
        courierust::courierust_io::Write::flush(&mut self.socket)
    }
}

struct Doubao {
    agent: Client,
    events_tls: TlsConnector,
    authorization: Zeroizing<String>,
    sessions: String,
}

impl Doubao {
    fn new(token: &str) -> Result<Self> {
        crabforge_io::check_request_privacy()?;
        let mut tls = TlsSettings::with_system_roots().map_err(anyhow::Error::msg)?;
        tls.alpn = vec![b"http/1.1".to_vec()];
        let events_tls = TlsConnector::new(TlsConfig {
            roots: tls.roots.clone(),
            now: tls.now,
            alpn: tls.alpn.clone(),
            ..Default::default()
        });
        let agent = Client::with_config(ClientConfig {
            tls: Some(tls),
            max_redirects: 0,
            connect_timeout: Some(Duration::from_secs(10)),
            read_timeout: Some(REQUEST_LIMIT),
            max_body: INPUT_LIMIT as usize,
            ..Default::default()
        });
        Ok(Self {
            agent,
            events_tls,
            authorization: Zeroizing::new(format!("Bearer {token}")),
            sessions: API.into(),
        })
    }

    fn inspect(&self) -> Result<bool> {
        let response = self
            .agent
            .request(&format!("{}?page_size=1", self.sessions), Method::GET)
            .header(
                "authorization",
                HeaderValue::from_bytes(self.authorization.as_bytes())?,
            )
            .timeout(REQUEST_LIMIT)
            .send()?;
        if matches!(response.status.as_u16(), 401 | 403) {
            return Ok(false);
        }
        Ok(response_json(response)?.get("code").and_then(Value::as_i64) == Some(0))
    }

    fn start(&self, request: &Value, model: &str, text: &str) -> Result<String> {
        let mut configuration = json!({"model": model});
        if let Some(effort) = request.get("reasoning_effort").and_then(Value::as_str) {
            configuration
                .as_object_mut()
                .unwrap()
                .insert("reasoning_effort".into(), effort.into());
        }
        let body = json!({"uuid":Uuid::new_v4().to_string(),
            "initial_events":[{"type":"user.message","contents":[{"type":"text","text":text}]}],
            "agent_config":{"model_config":configuration}});
        let request = nextjson::to_vec(&body).map_err(anyhow::Error::msg)?;
        let response = self
            .agent
            .request(&self.sessions, Method::POST)
            .header(
                "authorization",
                HeaderValue::from_bytes(self.authorization.as_bytes())?,
            )
            .timeout(REQUEST_LIMIT)
            .header("Content-Type", "application/json")
            .body(request)
            .send()?;
        let ids = response_json(response)?;
        ensure!(
            ids.get("code").and_then(Value::as_i64) == Some(0),
            "Doubao did not accept the session"
        );
        let session = resource_id(&ids["data"]["id"])?;
        let users = ids["data"]["messages"]
            .as_array()
            .context("missing Doubao messages")?;
        let user = users
            .iter()
            .find(|message| message["role"].as_str() == Some("user"))
            .context("missing Doubao user message")?;
        let message = resource_id(&user["id"])?;
        let url = Url::parse(&format!("{}/{session}/events/{message}", self.sessions))?;
        let start = std::time::Instant::now();
        let mut connected = None;
        for address in (url.host.as_str(), url.port).to_socket_addrs()? {
            let left = Duration::from_secs(10).saturating_sub(start.elapsed());
            if left.is_zero() {
                break;
            }
            if let Ok(socket) = courierust_net::connect(&address, Some(left)) {
                connected = Some(socket);
                break;
            }
        }
        let socket = Arc::new(connected.context("could not connect to Doubao events")?);
        courierust_net::configure(&socket, Some(REQUEST_LIMIT))?;
        socket.set_write_timeout(Some(Duration::from_secs(10)))?;
        let reader = EventReader {
            socket: socket.clone(),
            deadline: start + REQUEST_LIMIT,
        };
        #[cfg(test)]
        if url.scheme == "http" && socket.peer_addr()?.ip().is_loopback() {
            return self.events(&url, reader);
        }
        ensure!(url.scheme == "https", "Doubao events require TLS");
        let stream = self
            .events_tls
            .connect(&url.host, reader, socket)
            .map_err(anyhow::Error::msg)?;
        self.events(&url, stream)
    }

    fn events(
        &self,
        url: &Url,
        mut stream: impl courierust::courierust_io::Read + courierust::courierust_io::Write,
    ) -> Result<String> {
        let mut headers = HeaderMap::new();
        headers.insert(
            "host".into(),
            HeaderValue::from_bytes(url.authority().as_bytes())?,
        );
        headers.insert(
            "authorization".into(),
            HeaderValue::from_bytes(self.authorization.as_bytes())?,
        );
        headers.insert("accept".into(), "text/event-stream".into());
        headers.insert("connection".into(), "close".into());
        let mut head = Vec::new();
        h1::write_request_head(
            &mut head,
            &Method::GET,
            &url.path_and_query,
            Version::HTTP_11,
            &headers,
        )?;
        stream.write_all(&head)?;
        stream.flush()?;
        let (response, payload) = crabforge_io::stream::receive(stream, &Method::GET)?;
        ensure!(
            response.status.is_success(),
            "Doubao stream returned HTTP {}",
            response.status
        );
        ensure!(
            response
                .headers
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value
                    .split(';')
                    .next()
                    .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/event-stream"))),
            "Doubao did not return an event stream"
        );
        answer(payload.take(MAX_STREAM))
    }
}

fn response_json(response: Response<Body>) -> Result<Value> {
    ensure!(
        response.status.is_success(),
        "Doubao returned HTTP {}",
        response.status
    );
    let bytes = response.body.collect_limited(INPUT_LIMIT as usize)?;
    ensure!(
        (bytes.len() as u64) <= INPUT_LIMIT,
        "Doubao response exceeds its limit"
    );
    nextjson::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid Doubao response"))
}

fn resource_id(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 256
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        .context("invalid Doubao resource ID")
}

fn answer(mut source: impl BufRead) -> Result<String> {
    let mut blocks = BTreeMap::new();
    let mut line = String::new();
    let mut event = String::new();
    let mut data = String::new();
    let mut bytes = 0;
    loop {
        line.clear();
        let count = source.read_line(&mut line)?;
        ensure!(count != 0, "Doubao stream ended before the reply completed");
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            match event.as_str() {
                "text" => {
                    let frame: Value = nextjson::from_str(&data)
                        .map_err(|_| anyhow::anyhow!("invalid Doubao text event"))?;
                    let sequence = frame["seq"]
                        .as_u64()
                        .context("missing Doubao text sequence")?;
                    let text = frame["text"].as_str().context("missing Doubao text")?;
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        blocks.entry(sequence)
                    {
                        bytes += text.len();
                        ensure!(
                            bytes <= OUTPUT_LIMIT && sequence <= u64::from(u32::MAX),
                            "Doubao text exceeds its limit"
                        );
                        entry.insert(text.to_owned());
                    }
                }
                "message.completed" => {
                    let text = blocks.into_values().collect::<Vec<_>>().join("\n");
                    ensure!(!text.trim().is_empty(), "Doubao returned no text");
                    return Ok(text);
                }
                "message.failed" | "message.cancelled" | "error" => {
                    bail!("Doubao did not complete the reply")
                }
                _ => (),
            }
            event.clear();
            data.clear();
        } else if let Some(value) = line.strip_prefix("event:") {
            event = value.trim().to_owned();
        } else if let Some(value) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.strip_prefix(' ').unwrap_or(value));
            ensure!(
                data.len() <= OUTPUT_LIMIT * 2,
                "Doubao event exceeds its limit"
            );
        }
    }
}

fn write_reply(out: &mut impl Write, status: u16, reply: Value) -> Result<()> {
    writeln!(out, "{}", json!({"version":1,"status":status}))?;
    writeln!(out, "{reply}")?;
    Ok(())
}

fn execute(out: &mut impl Write) -> Result<()> {
    let operation = std::env::args()
        .nth(1)
        .context("missing plugin operation")?;
    let profile = PathBuf::from(
        std::env::var_os("CRABFORGE_SUBSCRIPTION_DIRECTORY").context("missing plugin profile")?,
    );
    let connected = profile.join(".crabforge-auth");
    if operation == "logout" {
        if let Err(error) = std::fs::remove_file(connected)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error.into());
        }
        return write_reply(out, 200, json!({}));
    }
    let model = std::env::var("DOUBAO_WORK_MODEL").unwrap_or_default();
    let token = Zeroizing::new(std::env::var("DOUBAO_WORK_USER_TOKEN").unwrap_or_default());
    let fingerprint = Sha256::digest(token.as_bytes());
    let configured = !model.is_empty()
        && model.len() <= 128
        && model.bytes().all(|b| b.is_ascii_graphic())
        && !token.is_empty()
        && token.len() <= 4096
        && token.bytes().all(|b| b.is_ascii_graphic());
    let verified = std::fs::File::open(&connected).ok().is_some_and(|file| {
        let mut state = Vec::new();
        file.take(33).read_to_end(&mut state).is_ok() && state.as_slice() == &fingerprint[..]
    });
    if !configured || (operation != "login" && !verified) {
        return if operation == "inspect" {
            write_reply(out, 200, json!({"connected":false,"models":[]}))
        } else {
            write_reply(
                out,
                401,
                json!({"error":"configure an authorized Doubao Work user token and model"}),
            )
        };
    }
    let api = Doubao::new(&token)?;
    match operation.as_str() {
        "login" => {
            if !api.inspect()? {
                return write_reply(out, 401, json!({"error":"Doubao authorization is invalid"}));
            }
            std::fs::write(connected, fingerprint)?;
            write_reply(out, 200, json!({}))
        }
        "inspect" => {
            let connected = api.inspect()?;
            let models = if connected { vec![model] } else { Vec::new() };
            write_reply(out, 200, json!({"connected":connected,"models":models}))
        }
        "complete" => {
            let mut bytes = Vec::new();
            io::stdin()
                .lock()
                .take(INPUT_LIMIT + 1)
                .read_to_end(&mut bytes)?;
            let request: Value = nextjson::from_slice(&bytes).unwrap_or(Value::Null);
            let prompt = request["messages"]
                .as_array()
                .filter(|messages| messages.len() == 1)
                .and_then(|messages| {
                    (messages[0]["role"].as_str() == Some("user"))
                        .then(|| messages[0]["content"].as_str())
                        .flatten()
                });
            let Some(text) = prompt
                .filter(|text| !text.trim().is_empty() && text.encode_utf16().count() <= 65535)
                .filter(|_| {
                    bytes.len() as u64 <= INPUT_LIMIT && request["model"].as_str() == Some(&model)
                })
            else {
                return write_reply(
                    out,
                    400,
                    json!({"error":"expected a single text prompt for the configured Doubao Work model"}),
                );
            };
            // Once session creation is attempted, a network failure can leave a visible
            // user message. Do not advertise the request as safe to submit again.
            let text = api.start(&request, &model, text)?;
            let id = format!("chatcmpl-{}", Uuid::new_v4());
            let created = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let choice = json!({"index":0,"message":{"role":"assistant","content":text},"finish_reason":"stop"});
            if request["stream"].as_bool() != Some(true) {
                return write_reply(
                    out,
                    200,
                    json!({"id":id,"object":"chat.completion","created":created,"model":model,"choices":[choice]}),
                );
            }
            writeln!(out, "{}", json!({"version":1,"status":200}))?;
            for (delta, finish) in [
                (choice["message"].clone(), Value::Null),
                (json!({}), json!("stop")),
            ] {
                let chunk = json!({"id":id,"object":"chat.completion.chunk","created":created,"model":model,"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
                write!(out, "data: {chunk}\n\n")?;
            }
            write!(out, "data: [DONE]\n\n")?;
            Ok(())
        }
        _ => write_reply(out, 400, json!({"error":"unknown plugin operation"})),
    }
}

fn main() {
    let mut out = io::stdout().lock();
    if execute(&mut out).is_err() {
        let _ = write_reply(
            &mut out,
            502,
            json!({"error":"Doubao Work rejected the operation or the connection ended"}),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabforge_test_support::server::{Incoming, Json, Router, any, get, serve};

    #[test]
    fn reply_uses_committed_text_in_sequence_order_and_requires_a_terminal_event() -> Result<()> {
        let stream = b"event: text.delta\ndata: {\"delta\":\"preview\"}\n\nevent: text\r\ndata: {\"seq\":5,\"text\":\"world\"}\r\n\r\nevent: text\ndata: {\"seq\":4,\"text\":\"hello\"}\n\nevent: message.completed\ndata: {}\n\n";
        assert_eq!(answer(&stream[..])?, "hello\nworld");
        assert!(answer(&stream[..stream.len() - 2]).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn official_flow_verifies_identity_scope_and_reads_only_the_created_reply() -> Result<()>
    {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let (observed, mut paths) = tokio::sync::mpsc::unbounded_channel();
        let server = tokio::spawn(serve(listener, Router::new().observe(observed)
            .route("/open-apis/agent/v1/sessions", any(|Incoming { headers, body, uri, .. }| async move {
                assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(), "Bearer fixture-token");
                if uri.query() == Some("page_size=1") {
                    assert!(body.is_empty());
                    return Json(json!({"code":0,"data":{"items":[]}}));
                }
                let value: Value = nextjson::from_slice(&body).unwrap();
                assert!(Uuid::parse_str(value["uuid"].as_str().unwrap()).is_ok());
                assert_eq!(value.pointer("/initial_events/0/type"), Some(&json!("user.message")));
                assert_eq!(value.pointer("/initial_events/0/contents/0/text"), Some(&json!("你好")));
                assert_eq!(value.pointer("/agent_config/model_config/model"), Some(&json!("model-fixture")));
                Json(json!({"code":0,"data":{"id":"session-fixture","messages":[{"id":"input-fixture","role":"user"}]}}))
            }))
            .route("/open-apis/agent/v1/sessions/session-fixture/events/input-fixture", get(|Incoming { headers, .. }| async move {
                assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(), "Bearer fixture-token");
                assert_eq!(headers.get("accept").unwrap().to_str().unwrap(), "text/event-stream");
                use futures_util::{stream,StreamExt};
                let events=stream::iter([Ok::<_,io::Error>("event: text\ndata: {\"id\":\"reply\",\"seq\":1,\"text\":\"你好\"}\n\nevent: message.completed\ndata: {}\n\n")]).chain(stream::pending());
                ([("content-type", "text/event-stream")], crabforge_io::Body::from_stream(events))
            }))));
        let reply = tokio::time::timeout(
            Duration::from_secs(10),
            tokio::task::spawn_blocking(move || {
                let mut api = Doubao::new("fixture-token")?;
                api.sessions = format!("http://{address}/open-apis/agent/v1/sessions");
                assert!(api.inspect()?);
                api.start(&Value::Null, "model-fixture", "你好")
            }),
        )
        .await???;
        assert_eq!(reply, "你好");
        assert_eq!(paths.try_recv()?, "/open-apis/agent/v1/sessions");
        assert_eq!(paths.try_recv()?, "/open-apis/agent/v1/sessions");
        assert_eq!(
            paths.try_recv()?,
            "/open-apis/agent/v1/sessions/session-fixture/events/input-fixture"
        );
        assert!(paths.try_recv().is_err());
        server.abort();
        Ok(())
    }
}
