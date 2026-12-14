//! Shared menu fitting for the Antigravity desktop catalog and local profiles.
use super::{Gateway, NativeProtocols, Route, json_response, keys::Access};
use crate::exchange::Response;
use courierust::courierust_http::StatusCode;
use nextjson::{NsonSerialize, json};

const MENU_LIMIT: usize = 32;
const LEVELS: [(&str, &str); 5] = [
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "XHigh"),
    ("max", "Max"),
];

fn levels(info: NativeProtocols) -> impl Iterator<Item = (&'static str, &'static str)> + Clone {
    LEVELS.into_iter().filter(move |(level, _)| {
        crate::config::effort::rank(level).is_some_and(|rank| info.efforts & (1 << rank) != 0)
    })
}

pub(super) fn requested(query: Option<&str>) -> bool {
    query.is_some_and(|query| {
        url::form_urlencoded::parse(query.as_bytes())
            .any(|(key, value)| key == "format" && value == "antigravity")
    })
}

#[derive(NsonSerialize)]
#[njson(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub(crate) model_id: String,
    display_name: String,
    #[njson(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<u32>,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    supports_images: bool,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    supports_thinking: bool,
}

pub(crate) struct Item<'a> {
    pub(crate) id: &'a str,
    pub(crate) label: &'a str,
    pub(crate) info: NativeProtocols,
}

impl Item<'_> {
    fn choices(&self, reserved: &impl Fn(&str) -> bool) -> usize {
        let count = levels(self.info).count();
        if count < 2
            || levels(self.info).any(|(level, _)| reserved(&format!("{}:{level}", self.id)))
        {
            return 1;
        }
        count
    }

    fn entry(&self, model_id: String, display_name: String) -> Entry {
        Entry {
            model_id,
            display_name,
            max_tokens: self.info.context_window(),
            max_output_tokens: self.info.max_output_tokens(),
            supports_images: self.info.images,
            supports_thinking: self.info.efforts > 1,
        }
    }
}

/// Reserve room for the complete starting model even when it occurs after
/// the first 32 models. Other families expand only into spare slots.
pub(crate) fn menu<'a>(
    items: impl Iterator<Item = Item<'a>>,
    start: Option<&str>,
    reserved: impl Fn(&str) -> bool,
) -> Vec<Entry> {
    let mut shown = Vec::with_capacity(MENU_LIMIT);
    let mut own = None;
    for item in items.filter(|item| item.info.text) {
        if start == Some(item.id) {
            let count = item.choices(&reserved);
            shown.truncate(MENU_LIMIT - count);
            own = Some((shown.len(), count));
        }
        if shown.len() < MENU_LIMIT {
            shown.push(item);
        }
        if shown.len() >= MENU_LIMIT && (start.is_none() || own.is_some()) {
            break;
        }
    }
    let extra = own.map_or(0, |(_, count)| count - 1);
    shown.truncate(MENU_LIMIT - extra);
    let mut room = MENU_LIMIT - shown.len() - extra;
    let mut list = Vec::with_capacity(MENU_LIMIT);
    for (i, item) in shown.into_iter().enumerate() {
        let expand = if let Some((_, count)) = own.filter(|(index, _)| *index == i) {
            count > 1
        } else if room > 0 {
            let count = item.choices(&reserved);
            if count > 1 && count - 1 <= room {
                room -= count - 1;
                true
            } else {
                false
            }
        } else {
            false
        };
        if expand {
            for (level, title) in levels(item.info) {
                list.push(item.entry(
                    format!("{}:{level}", item.id),
                    format!("{} ({title})", item.label),
                ));
            }
        } else {
            list.push(item.entry(item.id.to_owned(), item.label.to_owned()));
        }
    }
    list
}

pub(super) fn response(gw: &Gateway, access: &Access, query: Option<&str>) -> Response {
    let start = query.and_then(|q| {
        url::form_urlencoded::parse(q.as_bytes())
            .find_map(|(k, v)| (k == "start" && !v.is_empty()).then_some(v))
    });
    let items = access.agent_catalog(gw).filter_map(|(name, id)| {
        let route = gw.routes[id];
        let label = match route {
            Route::Model(t) if gw.config.providers[t.provider].models[t.model] == id => {
                return None;
            }
            Route::Group { index, .. } if name == id => gw
                .config
                .group_labels
                .get(&gw.group_ids[index]["group/".len()..])
                .map_or(name, String::as_str),
            _ => name,
        };
        Some(Item {
            id: name,
            label,
            info: route.protocols()?.for_agent(&gw.config, "antigravity", id),
        })
    });
    let list = menu(items, start.as_deref(), |key| {
        gw.resolve(key).is_some() || access.original(key) != key
    });
    json_response(StatusCode::OK, &json!({"list":list}))
}

/// Built-in subagent tiers and a lead switched to a built-in model use the
/// same Gemini path. A qualified custom selection or a key alias is explicit.
pub(super) fn agy_subagent<'a>(
    gw: &'a Gateway,
    caller: &super::Caller<'_>,
    api: super::Api<'_>,
    headers: &courierust::courierust_http::HeaderMap,
    requested: &str,
) -> Option<&'a str> {
    let target = gw.config.agy_subagent.as_str();
    if target.is_empty()
        || !matches!(api, super::Api::Gemini(_))
        || caller.agent.as_deref() != Some(crate::agents::AGY)
        || super::accounts::has_pin(headers)
        || caller.access.original(requested) != requested
    {
        return None;
    }
    let name = requested.strip_prefix("models/").unwrap_or(requested);
    if name.contains('/')
        || !name
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("gemini-"))
        || (name != requested && gw.resolve(requested).is_some())
    {
        return None;
    }
    // Check the gateway's own qualified ID directly. Never reinterpret it as
    // a client alias. Admission and metering still run on the selected route.
    let (id, &route) = gw.resolve(target)?;
    if let Route::Model(t) = route {
        let p = &gw.config.providers[t.provider];
        // A disappeared qualified ID must not resolve to a bare model of
        // the same spelling on an unrelated provider.
        if id.split_once('/') != Some((p.id.as_str(), p.models[t.model].as_str())) {
            return None;
        }
    }
    (caller.access.allows(gw, route) && caller.access.conversational(gw, route)).then_some(id)
}

/// An exact match, including a disabled or restricted route, always wins.
pub(super) fn pick<'a>(
    gw: &Gateway,
    access: &'a Access,
    requested: &'a str,
) -> Option<(&'a str, &'static str)> {
    let (name, suffix) = requested.rsplit_once(':')?;
    if access.original(requested) != requested || gw.resolve(requested).is_some() {
        return None;
    }
    let id = access.original(name);
    let (_, route) = gw.resolve_for(id, access)?;
    let (level, _) =
        levels(route.protocols()?).find(|(level, _)| suffix.eq_ignore_ascii_case(level))?;
    Some((id, level))
}
