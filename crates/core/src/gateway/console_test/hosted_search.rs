use super::*;
use crabforge_test_support::server::Json;
use nextjson::Value;

const LINK: &str = "https://example.org/page";
const FORMATS: [Format; 4] = [
    Format::Chat,
    Format::Responses,
    Format::Messages,
    Format::Gemini,
];

mod managed;

fn request(from: Format, stream: bool) -> (&'static str, Value) {
    match from {
        Format::Chat => (
            "/v1/chat/completions",
            json!({"model":"work/daily","messages":[{"role":"user","content":"query"}],"web_search_options":{},"stream":stream}),
        ),
        Format::Responses => (
            "/v1/responses",
            json!({"model":"work/daily","input":[{"type":"web_search_call","status":"completed","action":{"query":"previous-secret"}},{"role":"user","content":"query"}],"stream":stream,"tools":[{"type":"web_search_preview"}],"include":["web_search_call.action.sources","reasoning.encrypted_content"]}),
        ),
        Format::Messages => (
            "/v1/messages",
            json!({"model":"work/daily","messages":[{"role":"user","content":"query"}],"max_tokens":500,"tools":[{"type":"web_search_20250305","name":"web_search"}],"stream":stream}),
        ),
        Format::Gemini => (
            if stream {
                "/v1beta/models/work/daily:streamGenerateContent?alt=sse"
            } else {
                "/v1beta/models/work/daily:generateContent"
            },
            json!({"contents":[{"role":"user","parts":[{"text":"query"}]}],"tools":[{"googleSearch":{}}]}),
        ),
    }
}

fn reply(to: Format, model: &str, stream: bool, Incoming { uri, body, .. }: Incoming) -> Response {
    let v: Value = nextjson::from_slice(&body).unwrap();
    assert!(!v.to_string().contains("previous-secret"));
    if to != Format::Gemini {
        assert_eq!(v["model"], json!(model));
        assert_eq!(
            v.get("stream").and_then(Value::as_bool).unwrap_or(false),
            stream
        );
    }
    let (whole, events) = match to {
        Format::Chat => {
            assert_eq!(uri.path(), "/v1/chat/completions");
            assert_eq!(v["web_search_options"], json!({}));
            let answer = json!({"role":"assistant","content":"answer","annotations":[{"type":"url_citation","url_citation":{"url":LINK}}]});
            (
                json!({"choices":[{"message":answer,"finish_reason":"stop"}]}),
                vec![json!({"choices":[{"delta":answer,"finish_reason":"stop"}]})],
            )
        }
        Format::Responses => {
            assert_eq!(uri.path(), "/v1/responses");
            assert_eq!(v["tools"], json!([{"type":"web_search"}]));
            let page = json!({"type":"url_citation","url":LINK});
            let whole = json!({"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"query":"hidden"}},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"answer","annotations":[page]}]}]});
            let events = vec![
                json!({"type":"response.web_search_call.in_progress","output_index":0}),
                json!({"type":"response.output_text.delta","output_index":1,"content_index":0,"delta":"answer"}),
                json!({"type":"response.output_text.annotation.added","annotation":page}),
                json!({"type":"response.completed","response":whole}),
            ];
            (whole, events)
        }
        Format::Messages => {
            assert_eq!(uri.path(), "/v1/messages");
            assert_eq!(v["tools"][0]["type"], json!("web_search_20250305"));
            let blocks = vec![
                json!({"type":"server_tool_use","id":"s","name":"web_search","input":{"query":"hidden"}}),
                json!({"type":"web_search_tool_result","tool_use_id":"s","content":[{"type":"web_search_result","url":"https://example.org/extra"},{"type":"web_search_result","url":LINK,"encrypted_content":"hidden"},{"type":"web_search_result","url":"https://hidden@example.org/private"}]}),
                json!({"type":"text","text":"answer","citations":[{"type":"web_search_result_location","url":LINK}]}),
            ];
            let mut events = Vec::new();
            for (index, block) in blocks.iter().enumerate() {
                events.push(
                    json!({"type":"content_block_start","index":index,"content_block":block}),
                );
                events.push(json!({"type":"content_block_stop","index":index}));
            }
            events.push(json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}));
            events.push(json!({"type":"message_stop"}));
            (json!({"content":blocks,"stop_reason":"end_turn"}), events)
        }
        Format::Gemini => {
            assert_eq!(v["tools"], json!([{"googleSearch":{}}]));
            let action = if stream {
                "streamGenerateContent"
            } else {
                "generateContent"
            };
            assert_eq!(uri.path(), format!("/v1beta/models/{model}:{action}"));
            assert_eq!(uri.query(), stream.then_some("alt=sse"));
            let whole = json!({"candidates":[{"content":{"parts":[{"thought":true,"text":"hidden"},{"text":"answer"}]},"groundingMetadata":{"groundingChunks":[{"web":{"uri":LINK}}]},"finishReason":"STOP"}]});
            (whole.clone(), vec![whole])
        }
    };
    let close = [("connection", "close")];
    if !stream {
        return (close, Json(whole)).into_response();
    }
    let mut data = events
        .into_iter()
        .map(|v| format!("data: {v}\n\n"))
        .collect::<String>();
    if to == Format::Chat {
        data.push_str("data: [DONE]\n\n");
    }
    (close, [("content-type", "text/event-stream")], data).into_response()
}

#[tokio::test]
async fn hosted_search_translates_json_and_streams_in_twelve_directions() -> Result<()> {
    for (to, relay) in FORMATS
        .into_iter()
        .map(|to| (to, false))
        .chain([(Format::Responses, true), (Format::Messages, true)])
    {
        let (host, model, endpoints) = match (to, relay) {
            (Format::Responses, true) => (
                "relay.example.org",
                "relay-model",
                json!({"responses":"https://relay.example.org/v1"}),
            ),
            (Format::Messages, true) => (
                "relay.example.org",
                "relay-model",
                json!({"anthropic":"https://relay.example.org"}),
            ),
            (Format::Chat, _) => (
                "api.openai.com",
                "gpt-5-search-api",
                json!({"chat":"https://api.openai.com/v1"}),
            ),
            (Format::Responses, false) => (
                "api.openai.com",
                "gpt-4.1-mini",
                json!({"responses":"https://api.openai.com/v1"}),
            ),
            (Format::Messages, false) => (
                "api.anthropic.com",
                "claude-haiku-4-5",
                json!({"anthropic":"https://api.anthropic.com"}),
            ),
            (Format::Gemini, _) => (
                "generativelanguage.googleapis.com",
                "gemini-2.5-flash",
                json!({"gemini":"https://generativelanguage.googleapis.com"}),
            ),
        };
        let upstream = TcpListener::bind("127.0.0.1:0").await?;
        let (client, tls) = tls_fixture(host, upstream.local_addr()?, None)?;
        let server = tokio::spawn(async move {
            for stream in [false, true].into_iter().cycle().take(6) {
                let (tcp, _) = upstream.accept().await?;
                let routes = Router::new().fallback(post(move |req| async move {
                    reply(to, model, stream, req)
                }));
                serve_io(tls.accept(tcp).await?, Arc::new(routes)).await;
            }
            Ok::<_, anyhow::Error>(())
        });
        let dir = tempfile::tempdir()?;
        let config=Config::parse(&json!({"providers":[{"id":"work","models":["daily"],"model_ids":{"daily":model},"endpoints":endpoints,"searches":relay}]}).to_string())?;
        let router = router_with_client(
            config,
            "owner".to_owned(),
            Default::default(),
            dir.path(),
            client,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let gateway = tokio::spawn(crate::service::serve_local(listener, router));
        let client = Client::with_timeout(Duration::from_secs(8));
        for from in FORMATS.into_iter().filter(|&f| f != to) {
            for stream in [false, true] {
                let (path, body) = request(from, stream);
                let response = client
                    .post(format!("http://{addr}{path}"))
                    .bearer_auth("owner")
                    .body(body.to_string())
                    .send()
                    .await?;
                let status = response.status();
                let answer = response.text().await?;
                assert_eq!(status.as_u16(), 200, "{from:?} to {to:?}: {answer}");
                assert!(
                    answer.contains("answer")
                        && answer.contains(LINK)
                        && !answer.contains("hidden"),
                    "{from:?} to {to:?}: {answer}"
                );
                if stream {
                    let end = match from {
                        Format::Chat => "[DONE]",
                        Format::Responses => "response.completed",
                        Format::Messages => "message_stop",
                        Format::Gemini => "\"finishReason\":\"STOP\"",
                    };
                    assert!(answer.contains(end), "{answer}");
                } else if from != Format::Responses {
                    assert_eq!(answer.matches(LINK).count(), 1, "{answer}");
                }
                if from == Format::Responses {
                    let completion: Value = if stream {
                        let events = answer
                            .lines()
                            .filter_map(|line| line.strip_prefix("data: "))
                            .map(|data| nextjson::from_str::<Value>(data).unwrap())
                            .collect::<Vec<_>>();
                        let completed = &events.last().unwrap()["response"];
                        let item = &completed["output"][1];
                        let mut phases = Vec::new();
                        for event in &events {
                            if event.get("output_index") == Some(&json!(1)) {
                                phases.push(event["type"].as_str().unwrap());
                                assert_eq!(
                                    event.pointer("/item/id").or_else(|| event.get("item_id")),
                                    Some(&item["id"])
                                );
                                if event["type"] == json!("response.output_item.done") {
                                    assert_eq!(&event["item"], item);
                                }
                            }
                        }
                        assert_eq!(
                            phases,
                            [
                                "response.output_item.added",
                                "response.web_search_call.in_progress",
                                "response.web_search_call.completed",
                                "response.output_item.done"
                            ]
                        );
                        completed.clone()
                    } else {
                        nextjson::from_str(&answer).unwrap()
                    };
                    let output = completion["output"].as_array().unwrap();
                    assert_eq!(output.len(), 2);
                    assert!(!output[0].to_string().contains("/extra"));
                    assert_eq!(output[1]["type"], json!("web_search_call"));
                    assert_eq!(output[1]["status"], json!("completed"));
                    let links = output[1]["action"]["sources"].as_array().unwrap();
                    assert_eq!(links.len(), if to == Format::Messages { 2 } else { 1 });
                    assert_eq!(links[0], json!({"type":"url","url":LINK}));
                    if to == Format::Messages {
                        assert_eq!(links[1]["url"], json!("https://example.org/extra"));
                    }
                }
            }
        }
        gateway.abort();
        tokio::time::timeout(Duration::from_secs(8), server).await???;
    }
    Ok(())
}
