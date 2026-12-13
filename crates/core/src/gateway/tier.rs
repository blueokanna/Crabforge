//! Resolve service tiers independently for each destination. Keep the original
//! request for later fallbacks and preserve unrelated native JSON bytes.
use super::{Api, Conversation, Destination, Provider, keys::ServiceTier, routing::Candidate};
use crate::config::ModelTier;
use bytes::Bytes;
use std::ops::Range;

mod refusal;
pub(super) use refusal::Negotiation;

pub(super) fn anthropic_beta(
    mut request: crate::exchange::Submission,
    incoming: Option<&courierust::courierust_http::HeaderMap>,
    fast: bool,
) -> crate::exchange::Submission {
    const HEADER: &str = "anthropic-beta";
    const FAST: &str = "fast-mode-2026-02-01";
    let mut add = fast;
    if let Some(headers) = incoming {
        for value in headers.get_all(HEADER) {
            if add
                && value
                    .as_bytes()
                    .split(|&b| b == b',')
                    .any(|v| v.trim_ascii() == FAST.as_bytes())
            {
                add = false;
            }
            request = request.header(HEADER, value.clone());
        }
    }
    if add {
        request = request.header(HEADER, FAST);
    }
    request
}

pub(super) struct Field {
    pub member: usize,
    pub value: Range<usize>,
}

#[derive(Clone, Copy)]
pub(super) enum Edit {
    Preserve,
    Remove,
    Set(&'static str),
}

pub(super) fn requested(policy: ServiceTier, asked: Option<&'static str>) -> Option<&'static str> {
    match policy {
        ServiceTier::Follow => asked,
        ServiceTier::Standard => None,
        ServiceTier::Priority => Some("priority"),
        ServiceTier::Ultrafast => Some("ultrafast"),
    }
}

pub(super) fn decide(
    policy: ServiceTier,
    asked: Option<&'static str>,
    route: &str,
    provider: &Provider,
    candidate: &Candidate<'_>,
) -> Edit {
    let model = &provider.models[candidate.target.model];
    let destination = &candidate.destination;
    let max = candidate.target.protocols.max_tier;
    let speed = candidate.tier.zip(max).map(|(tier, max)| tier.min(max));
    let requested = requested(policy, asked);
    let mut chat_only = false;
    let codex = match destination {
        Destination::Conversation(Conversation::Codex, _) => true,
        Destination::Upstream(url, Api::Messages("messages"), _) => {
            return if url.host_str() == Some("api.anthropic.com")
                && (speed.is_some()
                    || matches!(requested, Some("priority" | "ultrafast" | "fast"))
                        && max.is_some())
            {
                Edit::Set("fast")
            } else {
                Edit::Preserve
            };
        }
        Destination::Upstream(url, api @ (Api::Chat(_) | Api::Responses(_)), _) => {
            chat_only = matches!(api, Api::Chat(_)) && url.host_str() == Some("api.openai.com");
            if provider.endpoints.vertex.is_some() || crate::bedrock::scope(url).is_some() {
                return Edit::Remove;
            }
            url.host_str() == Some("chatgpt.com")
        }
        Destination::SubscriptionPlugin(_) => false,
        _ => {
            return Edit::Remove;
        }
    };
    let tiers = provider
        .model_directory
        .as_ref()
        .and_then(|d| d.service_tiers.get(model));
    let ultra = tiers.is_some_and(|entries| entries.iter().any(|t| t.id == "ultrafast"));
    let desired = match (speed, requested) {
        (Some(ModelTier::Ultrafast), _) | (_, Some("ultrafast")) => {
            if chat_only
                || max == Some(ModelTier::Priority)
                || !ultra && (codex || tiers.is_some() || speed.is_none() && !route.contains('/'))
            {
                "priority"
            } else {
                "ultrafast"
            }
        }
        (Some(ModelTier::Priority), _) | (_, Some("fast" | "priority")) => "priority",
        _ if codex || policy == ServiceTier::Standard => return Edit::Remove,
        _ => return Edit::Preserve,
    };
    if !(desired == "priority" && provider.fast_offered.contains(model))
        && tiers.is_some_and(|entries| {
            (!entries.is_empty() || provider.model_variants.contains_key(model))
                && !entries.iter().any(|t| t.id == desired)
        })
    {
        return Edit::Remove;
    }
    Edit::Set(desired)
}

impl Edit {
    pub(super) fn translated(self, out: &mut nextjson::Map) {
        match self {
            Self::Preserve => (),
            Self::Remove => {
                out.remove("service_tier");
            }
            Self::Set(tier) => {
                let key = if tier == "fast" {
                    "speed"
                } else {
                    "service_tier"
                };
                out.insert(key.into(), tier.into());
            }
        }
    }

    pub(super) fn apply(
        self,
        bytes: &Bytes,
        model: &Range<usize>,
        field: Option<&Field>,
        original: Option<&'static str>,
    ) -> (Bytes, Range<usize>, Option<&'static str>) {
        let (range, replacement, sent) = match (self, field) {
            (Self::Preserve, _) | (Self::Remove, None) => {
                return (bytes.clone(), model.clone(), original);
            }
            (Self::Remove, Some(field)) => {
                let remove =
                    crate::json::member_range(bytes, field.member, field.value.end, model.start);
                (remove, String::new(), None)
            }
            (Self::Set(tier), Some(field)) => {
                let literal = format!("\"{tier}\"");
                if bytes[field.value.clone()].trim_ascii() == literal.as_bytes() {
                    return (bytes.clone(), model.clone(), Some(tier));
                }
                (field.value.clone(), literal, Some(tier))
            }
            (Self::Set(tier), None) => (
                model.end..model.end,
                format!(
                    ",\"{}\":\"{tier}\"",
                    if tier == "fast" {
                        "speed"
                    } else {
                        "service_tier"
                    }
                ),
                Some(tier),
            ),
        };
        let mut out = Vec::with_capacity(bytes.len() - range.len() + replacement.len());
        out.extend_from_slice(&bytes[..range.start]);
        out.extend_from_slice(replacement.as_bytes());
        let model = if range.end <= model.start {
            let start = out.len() + (model.start - range.end);
            start..start + model.len()
        } else {
            model.clone()
        };
        out.extend_from_slice(&bytes[range.end..]);
        (out.into(), model, sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::selection;

    #[test]
    fn messages_fast_preserves_beta_flags_and_edits_only_the_speed_field() {
        let api = Api::Messages("messages");
        let bytes = Bytes::from_static(
            br#"{"speed":"standard","model":"relay/m","metadata":{"speed":"other"},"messages":[]}"#,
        );
        let selected = selection(&bytes, api).unwrap();
        let (out, pos, sent) = Edit::Set("fast").apply(
            &bytes,
            &selected.range,
            selected.field.as_ref(),
            selected.tier,
        );
        assert_eq!(sent, Some("fast"));
        assert_eq!(&out[pos], br#""relay/m""#);
        assert_eq!(
            out,
            br#"{"speed":"fast","model":"relay/m","metadata":{"speed":"other"},"messages":[]}"#[..]
        );
        assert!(selection(br#"{"model":"m","speed":"fast","sp\u0065ed":null}"#, api).is_err());
        let mut headers = courierust::courierust_http::HeaderMap::new();
        headers.append("anthropic-beta".into(), "context-1".into());
        headers.append(
            "anthropic-beta".into(),
            "tools-2, fast-mode-2026-02-01".into(),
        );
        for (incoming, expected) in [
            (
                Some(&headers),
                vec!["context-1", "tools-2, fast-mode-2026-02-01"],
            ),
            (None, vec!["fast-mode-2026-02-01"]),
        ] {
            let request = anthropic_beta(
                crate::exchange::Submission::get("https://example.com/"),
                incoming,
                true,
            )
            .segments(Vec::new())
            .unwrap();
            assert_eq!(
                request
                    .request
                    .headers
                    .get_all("anthropic-beta")
                    .map(|v| v.to_str().unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn editing_tiers_preserves_model_offsets_and_unrelated_wire_bytes() {
        let api = Api::Chat("chat/completions");
        for input in [
            r#" {  "service_\u0074ier" : "auto" , "model" : "a/b", "x":1.20e+4 }"#,
            r#"{ "model" : "a/b",  "service_tier" : {"nested":null} , "x":1.20e+4 }"#,
            r#"{ "model" : "a/b", "x":1.20e+4 ,"service_tier":false }"#,
            r#"{ "model" : "a/b", "x":1.20e+4 }"#,
        ] {
            let bytes = Bytes::from_static(input.as_bytes());
            let selected = selection(&bytes, api).unwrap();
            for edit in [Edit::Remove, Edit::Set("priority")] {
                let (out, model, sent) = edit.apply(
                    &bytes,
                    &selected.range,
                    selected.field.as_ref(),
                    selected.tier,
                );
                let parsed = selection(&out, api).unwrap();
                assert_eq!(parsed.tier, sent);
                assert_eq!(parsed.field.is_some(), sent.is_some());
                assert_eq!(&out[model], br#""a/b""#);
                assert!(
                    std::str::from_utf8(&out)
                        .unwrap()
                        .contains(r#""x":1.20e+4"#)
                );
            }
        }
        assert!(
            selection(
                br#"{"model":"a","service_tier":null,"service_\u0074ier":"priority"}"#,
                api
            )
            .is_err()
        );
    }
}
