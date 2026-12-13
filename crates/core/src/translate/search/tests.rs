use super::*;
use crate::translate::{RequestOptions, convert_reply, convert_request};
use axum_core::response::IntoResponse;
use http_body_util::BodyExt;
use std::sync::Arc;

fn request(from: Format, to: Format, search: Option<Search>, body: &Value) -> Result<Value> {
    let options = RequestOptions {
        search,
        ..Default::default()
    };
    let converted = convert_request(
        from,
        to,
        body.to_string().as_bytes(),
        "target",
        options,
        |_, _| Ok(()),
    )?;
    nextjson::from_slice(&converted.body).map_err(anyhow::Error::msg)
}

#[test]
fn search_translation_preserves_domain_limits_and_distinguishes_client_functions() -> Result<()> {
    let body = json!({"input":"query","tools":[{"type":"web_search","filters":{"allowed_domains":["example.org"]}},{"type":"function","name":"lookup"}],"tool_choice":{"type":"web_search"}});
    let converted = request(
        Format::Responses,
        Format::Messages,
        Some(Search::Messages),
        &body,
    )?;
    assert_eq!(converted["tools"][0]["name"], json!("lookup"));
    assert!(crate::json::equivalent(
        &converted["tools"][1],
        &json!({"type":"web_search_20250305","name":"web_search","allowed_domains":["example.org"]})
    ));
    assert_eq!(
        converted["tool_choice"],
        json!({"type":"tool","name":"web_search"})
    );
    let roundtrip = request(
        Format::Messages,
        Format::Responses,
        Some(Search::Responses),
        &converted,
    )?;
    assert!(crate::json::equivalent(
        &roundtrip["tools"][1],
        &body["tools"][0]
    ));
    assert_eq!(roundtrip["tool_choice"], body["tool_choice"]);
    let mut serial = body.clone();
    serial
        .as_object_mut()
        .unwrap()
        .insert("parallel_tool_calls".into(), false.into());
    let forced = request(
        Format::Responses,
        Format::Messages,
        Some(Search::Messages),
        &serial,
    )?;
    assert_eq!(
        forced["tool_choice"]["disable_parallel_tool_use"],
        json!(true)
    );
    let serial = request(
        Format::Messages,
        Format::Responses,
        Some(Search::Responses),
        &forced,
    )?;
    assert_eq!(serial["parallel_tool_calls"], json!(false));
    for target in [None, Some(Search::OpenRouter), Some(Search::Chat)] {
        assert!(request(Format::Responses, Format::Chat, target, &body).is_err());
    }
    let plain = json!({"input":"query","tools":[{"type":"web_search_preview"},{"type":"function","name":"web_search"}]});
    let routing = request(
        Format::Responses,
        Format::Chat,
        Some(Search::OpenRouter),
        &plain,
    )?;
    assert_eq!(routing["plugins"], json!([{"id":"web"}]));
    assert_eq!(routing["tools"][0]["function"]["name"], json!("web_search"));
    let disabled = json!({"input":"query","tools":[{"type":"web_search"}],"tool_choice":"none"});
    let routing = request(
        Format::Responses,
        Format::Chat,
        Some(Search::OpenRouter),
        &disabled,
    )?;
    assert!(routing.get("plugins").is_none() && routing.get("tools").is_none());
    for tool in [
        json!({"type":"web_search","external_web_access":false}),
        json!({"type":"file_search"}),
    ] {
        let body = json!({"input":"query","tools":[tool]});
        assert!(
            request(
                Format::Responses,
                Format::Gemini,
                Some(Search::Gemini),
                &body
            )
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn hosted_search_and_function_choices_keep_their_protocol_scope() -> Result<()> {
    let google = |mode: Value| {
        json!({"contents":[{"role":"user","parts":[{"text":"query"}]}],
        "tools":[{"googleSearch":{}},{"functionDeclarations":[{"name":"lookup"}]}],
        "toolConfig":{"functionCallingConfig":mode}})
    };
    let convert = |mode| {
        request(
            Format::Gemini,
            Format::Responses,
            Some(Search::Responses),
            &google(mode),
        )
    };
    let disabled = convert(json!({"mode":"NONE"}))?;
    assert_eq!(disabled["tools"], json!([{"type":"web_search"}]));
    assert!(disabled.get("tool_choice").is_none());
    let forced = convert(json!({"mode":"ANY","allowedFunctionNames":["lookup"]}))?;
    assert_eq!(forced["tools"].as_array().unwrap().len(), 1);
    assert_eq!(forced["tools"][0]["type"], json!("function"));
    assert_eq!(
        forced["tool_choice"],
        json!({"type":"function","name":"lookup"})
    );
    assert!(convert(json!({"mode":"ANY"})).is_err());
    assert!(convert(json!({"mode":"ANY","allowedFunctionNames":["missing"]})).is_err());
    for declarations in [
        json!([{}]),
        json!([]),
        json!([{"name":"lookup","parameters":false}]),
    ] {
        for mode in ["NONE", "AUTO"] {
            let mut malformed = google(json!({"mode":mode}));
            malformed.as_object_mut().unwrap().insert(
                "tools".into(),
                json!([{"googleSearch":{}},{"functionDeclarations":declarations}]),
            );
            assert!(
                request(
                    Format::Gemini,
                    Format::Responses,
                    Some(Search::Responses),
                    &malformed
                )
                .is_err()
            );
        }
    }
    assert!(convert(json!({"mode":"AUTO","allowedFunctionNames":["lookup"]})).is_err());
    let forced = json!({"input":"query","tools":[{"type":"function","name":"web_search"},{"type":"web_search"}],"tool_choice":{"type":"function","name":"web_search"}});
    let converted = request(
        Format::Responses,
        Format::Chat,
        Some(Search::OpenRouter),
        &forced,
    )?;
    assert!(converted.get("plugins").is_none());
    assert_eq!(
        converted["tool_choice"]["function"]["name"],
        json!("web_search")
    );
    Ok(())
}

#[test]
fn chat_locations_and_google_search_use_the_destination_shape() -> Result<()> {
    let location = json!({"type":"approximate","approximate":{"city":"Seattle","country":"US"}});
    let chat = json!({"messages":[{"role":"user","content":"weather"}],"web_search_options":{"user_location":location,"search_context_size":"low"}});
    let response = request(
        Format::Chat,
        Format::Responses,
        Some(Search::Responses),
        &chat,
    )?;
    assert_eq!(
        response["tools"][0]["user_location"]["city"],
        json!("Seattle")
    );
    assert_eq!(response["tools"][0]["search_context_size"], json!("low"));
    let roundtrip = request(
        Format::Responses,
        Format::Chat,
        Some(Search::Chat),
        &response,
    )?;
    assert!(crate::json::equivalent(
        &roundtrip["web_search_options"],
        &chat["web_search_options"]
    ));
    assert!(request(Format::Chat, Format::Gemini, Some(Search::Gemini), &chat).is_err());
    let gemini = request(
        Format::Chat,
        Format::Gemini,
        Some(Search::Gemini),
        &json!({"messages":chat["messages"],"web_search_options":{}}),
    )?;
    assert_eq!(gemini["tools"], json!([{"googleSearch":{}}]));
    let ark = request(
        Format::Gemini,
        Format::Responses,
        Some(Search::Ark),
        &gemini,
    )?;
    assert_eq!(ark["tools"], json!([{"type":"web_search"}]));
    let located = request(
        Format::Chat,
        Format::Responses,
        Some(Search::Ark),
        &json!({"messages":chat["messages"],"web_search_options":{"user_location":{"type":"approximate","approximate":{"city":"Seattle","region":"WA","country":"US","timezone":"America/Los_Angeles"}}}}),
    )?;
    assert!(crate::json::equivalent(
        &located["tools"][0]["user_location"],
        &json!({"type":"approximate","city":"Seattle","region":"WA","country":"US"})
    ));
    Ok(())
}

async fn reply(from: Format, frames: &[Value], stream: bool) -> Result<String> {
    let upstream = if frames.len() == 1 {
        (
            [("content-type", "application/json")],
            frames[0].to_string(),
        )
            .into_response()
    } else {
        let data = frames
            .iter()
            .map(|v| format!("data: {v}\n\n"))
            .collect::<String>();
        ([("content-type", "text/event-stream")], data).into_response()
    };
    let permit = Arc::new(tokio::sync::Semaphore::new(1)).try_acquire_owned()?;
    let to = if from == Format::Chat {
        Format::Messages
    } else {
        Format::Chat
    };
    let converted = convert_reply(
        upstream,
        from,
        to,
        "model",
        crate::translate::ReplyOptions::new(stream),
        Arc::new(permit),
    )
    .await?;
    Ok(String::from_utf8(
        converted.into_body().collect().await?.to_bytes().to_vec(),
    )?)
}

#[tokio::test]
async fn translated_search_keeps_citations_once_and_hides_server_tool_arguments() -> Result<()> {
    let url = "https://example.org/result";
    let page = json!({"type":"url_citation","url":url});
    let citation =
        json!({"type":"web_search_result_location","url":url,"encrypted_index":"hidden"});
    let server =
        json!({"type":"server_tool_use","id":"s","name":"web_search","input":{"query":"hidden"}});
    let result = json!({"type":"web_search_tool_result","tool_use_id":"s","content":[{"type":"web_search_result","encrypted_content":"hidden"}]});
    let search = json!({"type":"web_search_call","status":"completed","action":{"query":"hidden"}});
    let response = json!({"status":"completed","output":[search,{"type":"message","role":"assistant","content":[{"type":"output_text","text":"answer","annotations":[page]}]}]});
    let messages = json!({"content":[server,result,{"type":"text","text":"answer","citations":[citation]}],"stop_reason":"end_turn"});
    let chat = json!({"choices":[{"message":{"role":"assistant","content":"answer","annotations":[{"type":"url_citation","url_citation":page}]},"finish_reason":"stop"}]});
    let gemini = json!({"candidates":[{"content":{"parts":[{"thought":true,"text":"hidden"},{"text":"answer"}]},"groundingMetadata":{"groundingChunks":[{"web":{"uri":url}},{"web":{"uri":"https://hidden@example.org/"}}]},"finishReason":"STOP"}]});
    let events = vec![
        json!({"type":"response.web_search_call.searching","output_index":0}),
        json!({"type":"response.output_item.done","output_index":0,"item":search}),
        json!({"type":"response.output_text.delta","output_index":1,"content_index":0,"delta":"answer"}),
        json!({"type":"response.output_text.annotation.added","annotation":page}),
        json!({"type":"response.completed","response":response}),
    ];
    let blocks = vec![
        json!({"type":"content_block_start","index":0,"content_block":server}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"hidden"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":result}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":{"type":"text","text":"answer"}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"citations_delta","citation":citation}}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
        json!({"type":"message_stop"}),
    ];
    for (from, input) in [
        (Format::Responses, vec![response.clone()]),
        (Format::Messages, vec![messages]),
        (Format::Gemini, vec![gemini]),
        (Format::Chat, vec![chat]),
        (Format::Responses, events),
        (Format::Messages, blocks),
    ] {
        for stream in [true, false] {
            let body = reply(from, &input, stream).await?;
            assert!(
                body.contains("answer") && !body.contains("hidden"),
                "{body}"
            );
            assert_eq!(body.matches(url).count(), 1, "{body}");
        }
    }
    let failed =
        json!({"status":"completed","output":[{"type":"web_search_call","status":"failed"}]});
    assert!(reply(Format::Responses, &[failed], false).await.is_err());
    let text = json!({"type":"text","text":"answer"});
    let read = json!({"type":"server_tool_use","id":"read","name":"deepseek_read_url","input":{"action":"read_link","url":"https://hidden.example"}});
    let page = json!({"type":"web_fetch_tool_result","tool_use_id":"read","content":{"type":"web_fetch_result"},"signature":"hidden"});
    let pages = json!({"content":[server,read,page,result,text],"stop_reason":"end_turn"});
    let answer = reply(Format::Messages, &[pages], false).await?;
    assert!(answer.contains("answer") && !answer.contains("hidden"));
    for content in [
        json!([read,{"type":"web_fetch_tool_result","tool_use_id":"read","content":{"type":"web_fetch_tool_result_error"}},text]),
        json!([read,{"type":"web_search_tool_result","tool_use_id":"read","content":[]},text]),
        json!([server, text]),
        json!([server, result, server, result, text]),
        json!([result, text]),
        json!([server,{"type":"web_search_tool_result","tool_use_id":"other","content":[]},text]),
    ] {
        let broken = json!({"content":content,"stop_reason":"end_turn"});
        assert!(reply(Format::Messages, &[broken], false).await.is_err());
    }
    let pending = [
        json!({"type":"response.web_search_call.in_progress","output_index":0}),
        json!({"type":"response.completed","response":{"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"answer"}]}]}}),
    ];
    for stream in [false, true] {
        assert!(reply(Format::Responses, &pending, stream).await.is_err());
        for previous in [
            json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"answer"}),
            json!({"type":"response.output_item.added","output_index":0,"item":{"type":"reasoning"}}),
            json!({"type":"response.output_item.added","output_index":0,"item":{"type":"web_search_call","action":{"type":"open_page"}}}),
        ] {
            let changed = [
                previous,
                json!({"type":"response.completed","response":response}),
            ];
            assert!(reply(Format::Responses, &changed, stream).await.is_err());
        }
        let mismatched = [
            json!({"type":"response.output_item.added","output_index":0,"item":{"type":"web_search_call","id":"first"}}),
            json!({"type":"response.web_search_call.completed","output_index":0,"item_id":"first"}),
            json!({"type":"response.completed","response":{"status":"completed","output":[{"type":"web_search_call","id":"second","status":"completed"},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"answer"}]}]}}),
        ];
        assert!(reply(Format::Responses, &mismatched, stream).await.is_err());
        let other_index = [
            json!({"type":"response.web_search_call.completed","output_index":0,"item_id":"same"}),
            json!({"type":"response.web_search_call.completed","output_index":1,"item_id":"same"}),
            json!({"type":"response.completed","response":{"status":"completed","output":[search,search,{"type":"message","role":"assistant","content":[{"type":"output_text","text":"answer"}]}]}}),
        ];
        assert!(
            reply(Format::Responses, &other_index, stream)
                .await
                .is_err()
        );
        let changed_action = [
            json!({"type":"response.output_item.done","output_index":0,"item":{"type":"web_search_call","status":"completed","action":{"type":"find"}}}),
            json!({"type":"response.completed","response":{"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"type":"search"}},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"answer"}]}]}}),
        ];
        assert!(
            reply(Format::Responses, &changed_action, stream)
                .await
                .is_err()
        );
    }
    Ok(())
}
