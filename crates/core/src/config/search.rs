use std::collections::BTreeSet;

string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SearchFirst {
        #[default]
        Provider => "provider",
        Api => "api",
    }
}

impl SearchFirst {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::Provider
    }
}

string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum SearchKeyPick {
        #[default]
        Rotate => "rotate",
        Order => "order",
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, nextjson::NsonDeserialize, nextjson::NsonSerialize,
)]
#[njson(default, deny_unknown_fields)]
pub struct SearchApiSettings {
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    pub pick: SearchKeyPick,
}

pub type SearchApis = std::collections::BTreeMap<String, SearchApiSettings>;

impl super::Config {
    pub fn set_search_api(&mut self, setting: &str) -> anyhow::Result<()> {
        let Some((name, value)) = setting.split_once('=') else {
            anyhow::bail!("expected API=on|off|rotate|order")
        };
        anyhow::ensure!(
            SearchService::from_wire(name).is_some(),
            "unknown search API"
        );
        let mut options = self.search_apis.get(name).copied().unwrap_or_default();
        match value {
            "on" | "off" => options.disabled = value == "off",
            _ => {
                options.pick = SearchKeyPick::from_wire(value)
                    .ok_or_else(|| anyhow::anyhow!("expected API=on|off|rotate|order"))?
            }
        }
        if options == SearchApiSettings::default() {
            self.search_apis.remove(name);
        } else {
            self.search_apis.insert(name.to_owned(), options);
        }
        Ok(())
    }

    pub(super) fn valid_search_apis(&self) -> bool {
        self.search_apis
            .keys()
            .all(|name| SearchService::from_wire(name).is_some())
    }
}

// Bare service names keep their existing meaning. The qualified spelling
// also works for providers named after a service, such as deepseek.
pub(crate) fn search_provider(value: &str) -> Option<&str> {
    let id = if let Some(id) = value.strip_prefix("provider:") {
        id
    } else {
        if matches!(value, "auto" | "off") || SearchService::from_wire(value).is_some() {
            return None;
        }
        value
    };
    (super::valid_id(id) && id != "group").then_some(id)
}

pub(crate) fn named_searcher(id: &str) -> bool {
    search_provider(id).is_some()
        || super::valid_model_ref(id)
        || id
            .strip_prefix("group/")
            .is_some_and(super::valid_group_name)
}

pub(super) fn valid_alternatives(entries: &[String]) -> bool {
    let mut seen = BTreeSet::new();
    entries.len() <= 8
        && entries
            .iter()
            .all(|id| named_searcher(id) && seen.insert(search_provider(id).unwrap_or(id)))
}

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum SearchService {
        Brave => "brave",
        Tavily => "tavily",
        Exa => "exa",
        Firecrawl => "firecrawl",
        You => "you",
        DeepSeek => "deepseek",
        Ollama => "ollama",
        Volcengine => "volcengine",
        Wsa => "wsa",
        TinyFish => "tinyfish",
        Jina => "jina",
        ContextDev => "contextdev",
        Searxng => "searxng",
    }
}

// Each service can appear only once. This bounds the number of exchanges
// and keeps an empty result from resubmitting a search to the same API.
pub(crate) fn search_plan(value: &str) -> Option<Vec<Vec<SearchService>>> {
    if value.contains('/') || value.len() > 256 {
        return None;
    }
    let mut seen = BTreeSet::new();
    value
        .split(',')
        .map(|stage| {
            stage
                .split('+')
                .map(|name| {
                    let service = SearchService::from_wire(name.trim())?;
                    seen.insert(service).then_some(service)
                })
                .collect()
        })
        .collect()
}
