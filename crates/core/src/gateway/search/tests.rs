use super::*;
use anyhow::Result;
use nextjson::json;

#[test]
fn openrouter_uses_one_web_plugin_and_preserves_provider_options() -> Result<()> {
    let rewrite = |raw: &str| -> Result<Value> {
        let bytes = Adapter::OpenRouter
            .rewrite(raw.as_bytes(), Some("openai/gpt-5-mini"), false)
            .unwrap()
            .unwrap();
        let v: Value = nextjson::from_slice(&bytes).map_err(anyhow::Error::msg)?;
        assert_eq!(v["model"], json!("openai/gpt-5-mini"));
        assert!(v.get("web_search_options").is_none());
        assert!(Adapter::OpenRouter.rewrite(&bytes, None, false).is_none());
        Ok(v)
    };
    for raw in [
        r#"{"model":"g","web_search_options":{"search_context_size":"medium"}}"#,
        r#"{ "web_search_options":{},"model":"g", "plugins": [] }"#,
        r#"{"tools":[{"type":"web_search_preview"}],"model":"g"}"#,
        r#"{"model":"g", "tools":[{"type":"web_\u0073earch"}]}"#,
        r#"{ "tools":[{"type":"web_search"}] , "web_search_options":{} , "model":"g" }"#,
        r#"{ "model":"g", "tools":[{"type":"web_search"}] , "web_search_options":{} }"#,
        r#"{ "web_search_options":{}, "model":"g", "tools":[{"type":"web_search"}] }"#,
    ] {
        let value = rewrite(raw)?;
        assert_eq!(value["plugins"], json!([{"id":"web"}]));
        assert!(value.get("tools").is_none());
    }
    let value = rewrite(
        r#"{"model":"g","plugins":[{"id":"file-parser"}],"tools":[{"type":"web_search"},{"type":"function","function":{"name":"web_search"}},{"type":"web_search_preview"}]}"#,
    )?;
    assert_eq!(value["plugins"], json!([{"id":"file-parser"},{"id":"web"}]));
    assert_eq!(
        value["tools"],
        json!([{"type":"function","function":{"name":"web_search"}}])
    );
    let value = rewrite(
        r#"{"web_search_options":{},"tools":[{"type":"web_search"}],"model":"g","plugins":[{"id":"web","engine":"native"}]}"#,
    )?;
    assert_eq!(value["plugins"], json!([{"id":"web","engine":"native"}]));
    assert!(value.get("tools").is_none());
    let bytes = Adapter::OpenRouter.rewrite(br#"{"model":"g","web_search_options":{},"plugins":[{"id":"web","engine":"native"},{"id":"file-parser","limit":1.00e+2},{"id":"w\u0065b"}]}"#, None,false).unwrap().unwrap();
    assert_eq!(bytes,br#"{"model":"g","plugins":[{"id":"web","engine":"native"},{"id":"file-parser","limit":1.00e+2}]}"#[..]);
    let disabled = rewrite(
        r#"{"tools":[{"type":"web_search"}],"tool_choice":"none","parallel_tool_calls":false,"model":"g"}"#,
    )?;
    assert_eq!(disabled, json!({"model":"openai/gpt-5-mini"}));
    let disabled = rewrite(
        r#"{"web_search_options":{},"plugins":[{"id":"web"},{"id":"file-parser"},{"id":"web"}],"tool_choice":"none","model":"g"}"#,
    )?;
    assert_eq!(disabled["plugins"], json!([{"id":"file-parser"}]));
    let disabled = rewrite(r#"{"plugins":[{"id":"web"}],"model":"g","tool_choice":"none"}"#)?;
    assert_eq!(disabled, json!({"model":"openai/gpt-5-mini"}));
    let client = rewrite(
        r#"{"model":"g","tools":[{"type":"web_search"},{"type":"function","function":{"name":"lookup"}}],"tool_choice":{"type":"function","function":{"name":"lookup"}}}"#,
    )?;
    assert!(client.get("plugins").is_none());
    assert_eq!(client["tool_choice"]["function"]["name"], json!("lookup"));
    for adapter in [Adapter::Ark, Adapter::OpenRouter] {
        assert!(adapter.rewrite(br#"{"model":"g","tools":[{"type":"web_search","filters":{"allowed_domains":["example.org"]}}]}"#,None,false).unwrap().is_err());
        assert!(
            adapter
                .rewrite(
                    br#"{"model":"m","tools":[{"type":"web_search","external_web_access":false}]}"#,
                    None,
                    false
                )
                .unwrap()
                .is_err()
        );
    }
    for raw in [
        r#"{"model":"g","web_search_options":{},"plugins":{}}"#,
        r#"{"model":"g","web_search_options":{},"plugins":[null]}"#,
        r#"{"model":"g","web_search_options":{},"plugins":[{"id":123}]}"#,
    ] {
        assert!(
            Adapter::OpenRouter
                .rewrite(raw.as_bytes(), None, false)
                .unwrap()
                .is_err()
        );
    }
    for raw in [
        r#"{"model":"g","tools":[{"type":"function","function":{"name":"web_search"}}]}"#,
        r#"{"model":"g","web_search_options":null}"#,
        r#"{"model":"g","plugins":[{"id":"file-parser"}],"tool_choice":"none"}"#,
        r#"{"model":"g","messages":[{"role":"user","content":"web_search"}]}"#,
    ] {
        assert!(
            Adapter::OpenRouter
                .rewrite(raw.as_bytes(), None, false)
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn ark_filters_only_top_level_includes_and_search_tools() -> Result<()> {
    for raw in [
        r#"{ "include" : ["file_search_call.results"], "model":"m" }"#,
        r#"{"model":"m", "include":["message.input_image.image_url"]}"#,
        r#"{"model":"m", "incl\u0075de":["web_search_call.action.sources"]}"#,
    ] {
        let out = Adapter::Ark
            .rewrite(raw.as_bytes(), None, false)
            .unwrap()
            .unwrap();
        assert_eq!(
            nextjson::from_slice::<Value>(&out).map_err(anyhow::Error::msg)?,
            json!({"model":"m"})
        );
    }
    let raw = br#"{"input":"web_search","model":"m","tools":[{"type":"web_search","sources":["doubao"]}],"include":["reasoning.encrypted_content"]}"#;
    assert!(Adapter::Ark.rewrite(raw, None, false).is_none());
    for path in ["api/v3", "api/coding/v3", "api/plan/v3"] {
        let url = Url::parse(&format!(
            "https://ark.cn-beijing.volces.com/{path}/responses"
        ))?;
        assert!(Adapter::at(Api::Responses("responses"), &url) == Some(Adapter::Ark));
    }
    for host in [
        "ark.cn-beijing.volces.com:8443",
        "ark.cn-beijing.volces.com.example.org",
        "ark.other.volces.com",
    ] {
        let url = Url::parse(&format!("https://{host}/api/v3/responses"))?;
        assert!(Adapter::at(Api::Responses("responses"), &url).is_none());
    }
    Ok(())
}
