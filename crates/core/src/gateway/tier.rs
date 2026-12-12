//! Apply the caller's OpenAI service tier to each selected destination. Only
//! the top-level member changes. Keep the original body for later fallbacks.
use super::{AccountSubscription, Api, Conversation, Destination, Provider, keys::ServiceTier};
use bytes::Bytes;
use std::ops::Range;

pub(super) struct Field {
    pub member: usize,
    pub value: Range<usize>,
}

pub(super) enum Edit {
    Preserve,
    Remove,
    Set(&'static str),
}

pub(super) fn decide(
    policy: ServiceTier,
    asked: Option<&'static str>,
    route: &str,
    provider: &Provider,
    model: &str,
    destination: &Destination<'_>,
) -> Edit {
    let codex = match destination {
        Destination::Conversation(Conversation::Subscription(AccountSubscription::Codex), _) => {
            true
        }
        Destination::Upstream(url, Api::Chat(_) | Api::Responses(_), _) => {
            url.host_str() == Some("chatgpt.com")
        }
        Destination::SubscriptionPlugin(_) => false,
        _ => {
            return if policy == ServiceTier::Follow {
                Edit::Preserve
            } else {
                Edit::Remove
            };
        }
    };
    let tiers = provider
        .model_directory
        .as_ref()
        .and_then(|d| d.service_tiers.get(model));
    let ultra = tiers.is_some_and(|entries| entries.iter().any(|t| t.id == "ultrafast"));
    let desired = match policy {
        ServiceTier::Follow if asked == Some("fast") => "priority",
        ServiceTier::Follow if codex && !matches!(asked, Some("priority" | "ultrafast")) => {
            return Edit::Remove;
        }
        ServiceTier::Follow => return Edit::Preserve,
        ServiceTier::Standard => return Edit::Remove,
        ServiceTier::Priority => "priority",
        ServiceTier::Ultrafast if !ultra && (codex || !route.contains('/') || tiers.is_some()) => {
            "priority"
        }
        ServiceTier::Ultrafast => "ultrafast",
    };
    if tiers.is_some_and(|entries| !entries.is_empty() && !entries.iter().any(|t| t.id == desired))
    {
        return Edit::Remove;
    }
    Edit::Set(desired)
}

impl Edit {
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
                let left = bytes[..field.member].trim_ascii_end();
                let end = field.value.end;
                let remove = if left.ends_with(b",") {
                    left.len() - 1..end
                } else {
                    // The model is a required, separate member, so a comma
                    // always follows the tier when it is first.
                    field.member..bytes.len() - bytes[end..].trim_ascii_start().len() + 1
                };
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
                format!(",\"service_tier\":\"{tier}\""),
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
