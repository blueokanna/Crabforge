use super::*;

#[tokio::test(start_paused = true)]
async fn auto_search_ranks_original_models_and_rechecks_cooldowns_on_cached_routes() -> Result<()> {
    use crate::{
        config,
        gateway::{
            self,
            keys::Access,
            mcp::web::{Backend, backend},
        },
    };
    let root = tempfile::tempdir()?;
    let cfg = config::Config::parse(
        r#"{
        "providers":[
            {"id":"a","models":["openai/gpt-5-mini"],"endpoints":{"chat":"https://openrouter.ai/api/v1","anthropic":"https://openrouter.ai/api"}},
            {"id":"b","models":["gpt-5","local","gpt-5-mini"],"model_ids":{"local":"gpt-4.1-mini"},"endpoints":{"responses":"https://api.openai.com/v1"}},
            {"id":"z","models":["claude-sonnet-4"],"endpoints":{"anthropic":"https://api.anthropic.com"}}
        ],"model_prices":{"b/gpt-5":{"input":0,"output":0},"b/local":{"input":1,"output":1},"b/gpt-5-mini":{"input":2,"output":3}},
        "groups":{"pair":["b/local","a/openai/gpt-5-mini"],"switch":["b/local","z/claude-sonnet-4"],"nested":["group/switch"]},
        "group_picks":{"switch":"z/claude-sonnet-4"}}"#,
    )?;
    let gw = gateway::router(cfg, "owner".into(), Default::default(), root.path())?;
    let access = Access::default();
    let chosen = |configured| {
        let Some(Backend::Model(wire, id)) = backend(&gw, &access, configured) else {
            panic!("missing search candidate")
        };
        (wire, id.to_owned())
    };
    let rest = |index: usize, model| {
        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::RETRY_AFTER,
            http::HeaderValue::from_static("15"),
        );
        gw.rate_limits[index].observe(model, &headers);
    };
    assert_eq!(chosen("b").1, "b/local");
    let providers = gw.search_routes.0.get().unwrap();
    assert!(providers[0].get().is_none() && providers[2].get().is_none());
    assert_eq!(chosen("auto").1, "z/claude-sonnet-4");
    assert_eq!(chosen("provider:b").1, "b/local");
    assert!(chosen("group/nested").0 == Wire::Messages);
    let saved = std::collections::BTreeMap::from([("switch".into(), "b/local".into())]);
    assert!(matches!(
        super::super::select(&gw, &access, "group/nested", &saved, &Default::default()),
        Some(Backend::Model(Wire::Responses, _))
    ));
    assert!(chosen("group/pair").0 == Wire::Responses);
    assert!(backend(&gw, &access, "provider:gone").is_none());
    rest(2, "claude-sonnet-4");
    assert_eq!(chosen("auto").1, "b/local");
    rest(1, "gpt-4.1-mini");
    assert!(chosen("group/pair").0 == Wire::Chat);
    assert_eq!(chosen("auto").1, "b/gpt-5-mini");
    assert_eq!(chosen("b").1, "b/gpt-5-mini");
    assert_eq!(chosen("b/local").1, "b/local");
    rest(1, "gpt-5-mini");
    rest(1, "gpt-5");
    assert_eq!(chosen("b").1, "b/local");
    let (wire, id) = chosen("auto");
    assert!(wire == Wire::Chat);
    assert_eq!(id, "a/openai/gpt-5-mini");
    assert!(chosen(&id).0 == Wire::Chat);
    rest(0, "openai/gpt-5-mini");
    assert_eq!(chosen("auto").1, "z/claude-sonnet-4");
    tokio::time::advance(std::time::Duration::from_secs(15)).await;
    assert_eq!(chosen("auto").1, "z/claude-sonnet-4");
    Ok(())
}

#[test]
fn declared_search_is_scoped_to_configured_native_apis() -> Result<()> {
    use crate::config::Config;
    let mut config = Config::parse(
        r#"{"providers":[
        {"id":"relay","models":["daily","chat"],"endpoints":{"anthropic":"https://relay.example","responses":"https://relay.example/v1","chat":"https://relay.example/v1"},"model_apis":{"chat":"chat"}},
        {"id":"cmd","models":["daily","meta/muse-spark-1.3","unknown"],"model_ids":{"daily":"claude-haiku-5-5"},"endpoints":{"responses":"https://api.commandcode.ai/v1","anthropic":"https://api.commandcode.ai"}}
    ]}"#,
    )?;
    let providers = super::super::search_providers;
    assert_eq!(providers(&config), ["cmd"]);
    let command = &config.providers[1];
    for auto in [true, false] {
        assert!(Wire::Messages.supports(command, "daily", auto));
        assert!(!Wire::Responses.supports(command, "daily", auto));
        assert!(Wire::Responses.supports(command, "meta/muse-spark-1.3", auto));
        assert!(!Wire::Messages.supports(command, "meta/muse-spark-1.3", auto));
        assert!(
            !Wire::NATIVE
                .iter()
                .any(|w| w.supports(command, "unknown", auto))
        );
    }
    let relay = &mut config.providers[0];
    relay.searches = true;
    assert!(Wire::Messages.supports(relay, "daily", true));
    assert!(Wire::Responses.supports(relay, "daily", true));
    assert!(!Wire::NATIVE.iter().any(|w| w.supports(relay, "chat", true)));
    assert_eq!(providers(&config), ["relay", "cmd"]);
    let relay = &mut config.providers[0];
    let old = relay.clone();
    relay.endpoints.responses.clear();
    relay.endpoints.anthropic.clear();
    relay.reconcile_endpoints(&old);
    assert!(!relay.searches);
    Ok(())
}

#[test]
fn native_search_uses_only_supported_wire_options() -> Result<()> {
    let q = Query::parse(
        &json!({"query":"q","allowed_domains":["example.org"],"blocked_domains":["old.example.org"],"search_context_size":"high","recency_days":3}),
        6,
    )?;
    let chat = Wire::Chat.payload("p/chat", &q)?;
    assert_eq!(
        chat["web_search_options"]["search_context_size"],
        json!("high")
    );
    assert_eq!(chat["messages"][1]["content"], json!(q.scoped()));
    let messages = Wire::Messages.payload("p/m", &q)?;
    let tool = &messages["tools"][0];
    assert_eq!(tool["type"], json!("web_search_20250305"));
    assert_eq!(tool["allowed_domains"], json!(q.allowed));
    assert!(tool.get("blocked_domains").is_none());
    assert_eq!(messages["messages"][0]["content"], json!(q.scoped()));
    let gemini = Wire::Gemini.payload("p/g", &q)?;
    assert_eq!(gemini["tools"][0]["googleSearch"], json!({}));
    assert!(gemini.get("model").is_none());
    assert_eq!(gemini["contents"][0]["parts"][0]["text"], json!(q.scoped()));
    let openai = Url::parse("https://api.openai.com/v1/responses")?;
    let gemini = Url::parse(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
    )?;
    let provider = crate::config::Config::parse(
        r#"{"providers":[{"id":"p","models":["m"],"endpoints":{"responses":"https://api.openai.com/v1"}}]}"#,
    )?;
    let recognizes = |wire: Wire, id| {
        search::capability(
            &provider.providers[0],
            wire.api().unwrap(),
            if wire == Wire::Gemini {
                &gemini
            } else {
                &openai
            },
            id,
        )
        .is_some()
    };
    assert!(recognizes(Wire::Responses, "gpt-5.4"));
    assert!(!recognizes(Wire::Responses, "gpt-5-search-api"));
    assert!(recognizes(Wire::Chat, "gpt-5-search-api"));
    assert!(recognizes(Wire::Gemini, "models/gemini-2.5-flash"));
    for id in [
        "gpt-50",
        "gpt-4o-audio-preview",
        "gpt-4.1-nano",
        "gemini-3-pro-image-preview",
        "gemini-3.1-flash-tts",
    ] {
        assert!(!Wire::NATIVE.iter().any(|w| recognizes(*w, id)), "{id}");
    }
    Ok(())
}

#[test]
fn citations_are_visible_only_for_complete_searches() -> Result<()> {
    let q = Query::parse(&json!({"query":"q","count":1}), 6)?;
    let page = "https://example.org/guide";
    let gemini = json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"thought":true,"text":"private"},{"text":"visible"}]},"groundingMetadata":{"groundingChunks":[{"web":{"uri":page,"title":"Guide"}}]}}]});
    let chat = json!({"choices":[{"finish_reason":"stop","message":{"content":"visible","annotations":[{"type":"url_citation","url_citation":{"url":page,"title":"Guide"}}]}}]});
    let messages = json!({"stop_reason":"end_turn","content":[{"type":"server_tool_use","name":"web_search","id":"s"},{"type":"web_search_tool_result","tool_use_id":"s","content":[{"type":"web_search_result","url":"https://example.org/other"},{"type":"web_search_result","url":page}]},{"type":"text","text":"visible","citations":[{"type":"web_search_result_location","url":page,"title":"Guide","cited_text":"quoted"}]}]});
    let response = json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":[{"url":"https://example.org/other"},{"url":page}]}},{"type":"message","content":[{"type":"output_text","text":"visible","annotations":[{"type":"url_citation","url":page,"title":"Guide"}]}]}]});
    for (wire, reply) in [
        (Wire::Chat, chat),
        (Wire::Messages, messages),
        (Wire::Gemini, gemini),
        (Wire::Responses, response),
    ] {
        let answer = read(wire, &reply, &q)?;
        assert!(
            answer.contains("visible") && answer.contains("Guide") && !answer.contains("private"),
            "{answer}"
        );
        assert_eq!(answer.matches(page).count(), 1);
        assert!(!answer.contains("/other"));
        let denied = Query::parse(&json!({"query":"q","blocked_domains":["example.org"]}), 6)?;
        assert_eq!(read(wire, &reply, &denied)?, "No matching sources found.");
    }
    for (wire, reply) in [
        (
            Wire::Messages,
            json!({"content":[{"type":"server_tool_use","name":"web_search","id":"s"},{"type":"web_search_tool_result","tool_use_id":"other","content":[]}]}),
        ),
        (
            Wire::Messages,
            json!({"content":[{"type":"server_tool_use","name":"web_search","id":"s"},{"type":"text","text":"answer","citations":[{"type":"web_search_result_location","url":page}]}]}),
        ),
        (
            Wire::Responses,
            json!({"output":[{"type":"web_search_call","status":"completed","action":{"type":"invalid"}}]}),
        ),
        (
            Wire::Responses,
            json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":"hidden"}}]}),
        ),
        (
            Wire::Responses,
            json!({"status":"incomplete","output":[{"type":"web_search_call","status":"completed"}]}),
        ),
        (
            Wire::Responses,
            json!({"output":[{"type":"web_search_call","status":"completed"},{"type":"web_search_call","status":"failed"}]}),
        ),
        (
            Wire::Messages,
            json!({"content":[{"type":"web_search_tool_result","content":{"type":"web_search_tool_result_error"}}]}),
        ),
        (
            Wire::Messages,
            json!({"content":[{"type":"web_search_tool_result","content":[{"type":"web_search_tool_result_error","error_code":"unavailable"}]}]}),
        ),
        (
            Wire::Messages,
            json!({"stop_reason":"max_tokens","content":[{"type":"web_search_tool_result","content":[]}]}),
        ),
        (
            Wire::Gemini,
            json!({"candidates":[{"finishReason":"SAFETY","groundingMetadata":{"groundingChunks":[{"web":{"uri":page}}]}}]}),
        ),
        (
            Wire::Chat,
            json!({"choices":[{"finish_reason":"length","message":{"annotations":[{"type":"url_citation","url_citation":{"url":page}}]}}]}),
        ),
        (
            Wire::Chat,
            json!({"choices":[{"message":{"content":"no sources"}}]}),
        ),
    ] {
        assert!(read(wire, &reply, &q).is_err(), "{reply}");
    }
    Ok(())
}
