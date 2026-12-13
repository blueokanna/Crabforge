//! A request takes one UTC clock reading for admission, ranking and settlement.
use super::{Config, Provider, valid_model_id, valid_model_ref};
use crate::usage::Prices;
use anyhow::{Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use tzcraft::Ticks;

#[derive(Clone, Copy, Default)]
pub(super) struct CatalogTraits {
    pub released: u32,
    pub reasoning: bool,
    pub images: bool,
    pub non_text: bool,
}

type CatalogEntry = ((&'static str, &'static str), (u16, u16, u16));
include!(concat!(env!("OUT_DIR"), "/catalog_prices.rs"));

fn metadata(provider: &str, model: &str) -> Option<(u16, u16, u16)> {
    let row = MODEL_INDEX
        .binary_search_by_key(&(provider, model), |r| r.0)
        .ok()?;
    Some(MODEL_INDEX[row].1)
}

fn listed(provider: &str, model: &str) -> Option<(Prices, &'static [PriceTier])> {
    let i = metadata(provider, model)?.0.checked_sub(1)?;
    Some(TARIFFS[usize::from(i)])
}

impl Provider {
    pub(super) fn copilot(&self) -> bool {
        self.subscription_plugin.as_deref() == Some("copilot-subscription")
            || matches!(self.id.as_str(), "copilot" | "github-copilot")
            || self
                .catalog
                .split(|c: char| c == ',' || c.is_whitespace())
                .any(|id| id == "github-copilot")
            || [
                &self.endpoints.chat,
                &self.endpoints.responses,
                &self.endpoints.anthropic,
            ]
            .into_iter()
            .any(|base| {
                !base.is_empty()
                    && url::Url::parse(base).is_ok_and(|u| {
                        u.scheme() == "https"
                            && u.port().is_none()
                            && matches!(
                                u.domain(),
                                Some(
                                    "api.githubcopilot.com"
                                        | "api.individual.githubcopilot.com"
                                        | "api.business.githubcopilot.com"
                                        | "api.enterprise.githubcopilot.com"
                                )
                            )
                    })
            })
    }

    pub(super) fn catalog_ids(&self) -> &str {
        match self.catalog.trim() {
            "" => {
                endpoint_catalog(self).unwrap_or_else(|| super::groups::default_catalog(&self.id))
            }
            custom => custom,
        }
    }

    pub(super) fn catalog_traits(&self, model: &str) -> (CatalogTraits, Option<f64>) {
        let model = self.original_id(model);
        let maker = metadata("", model);
        let info = self
            .catalog_ids()
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .find_map(|id| metadata(id, model)?.2.checked_sub(1))
            .or_else(|| maker?.2.checked_sub(1))
            .map(|index| TRAITS[usize::from(index)])
            .unwrap_or_default();
        let price = maker
            .and_then(|m| m.0.checked_sub(1))
            .map(|i| TARIFFS[usize::from(i)].0.output);
        (info, price)
    }

    pub(super) fn catalog_limits(&self, model: &str) -> (Option<u32>, Option<u32>) {
        let model = self.original_id(model);
        let mut result = (None, None);
        for id in self
            .catalog_ids()
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .chain(std::iter::once(""))
        {
            if let Some(i) = metadata(id, model).and_then(|(_, size, _)| size.checked_sub(1)) {
                let (context, output) = SIZES[usize::from(i)];
                result.0 = result.0.or(context);
                result.1 = result.1.or(output);
                if result.0.is_some() && result.1.is_some() {
                    break;
                }
            }
        }
        result
    }
}

fn endpoint_catalog(p: &Provider) -> Option<&'static str> {
    if p.remote_gateway
        || p.web_site.is_some()
        || p.endpoints.vertex.is_some()
        || p.subscription_plugin.is_some()
    {
        return None;
    }
    let e = &p.endpoints;
    let mut matched = None;
    for url in [&e.chat, &e.responses, &e.anthropic, &e.gemini] {
        if url.is_empty() {
            continue;
        }
        if let Ok(i) = CATALOG_APIS.binary_search_by_key(&url.trim_end_matches('/'), |r| r.0) {
            let id = CATALOG_APIS[i].1;
            if matched.is_some_and(|m| m != id) {
                return None;
            }
            matched = Some(id);
        }
    }
    matched
}

#[derive(Clone, Copy, PartialEq, Eq, NsonSerialize, NsonDeserialize)]
pub struct BillingTime {
    day: u8,
    minute: u16,
}

impl BillingTime {
    pub(crate) fn at(seconds: u64) -> Option<Self> {
        let at = Ticks::from_timestamp(i64::try_from(seconds).ok()?, 0).ok()?;
        Self::try_from(at).ok()
    }
}

impl Default for BillingTime {
    fn default() -> Self {
        let now = crate::timestamps::from_system_time(std::time::SystemTime::now());
        Self::try_from(now).expect("current UTC billing date")
    }
}

impl TryFrom<Ticks> for BillingTime {
    type Error = tzcraft::Error;

    fn try_from(value: Ticks) -> tzcraft::Result<Self> {
        let utc = value.to_civil_utc()?;
        if !(-9999..=9999).contains(&utc.year()) {
            return Err(tzcraft::Error::out_of_range("billing year"));
        }
        Ok(Self {
            day: utc.weekday().number_from_monday(),
            minute: (utc.hour() * 60 + utc.minute()) as u16,
        })
    }
}

#[derive(Clone, Debug, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct RateWindow {
    pub start: String,
    pub end: String,
    pub rate: f64,
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<u8>,
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
}

fn minutes(value: &str) -> Option<u16> {
    let [a, b, b':', c, d] = *value.as_bytes() else {
        return None;
    };
    if ![a, b, c, d].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let h = (a - b'0') * 10 + (b - b'0');
    let m = (c - b'0') * 10 + (d - b'0');
    (h < 24 && m < 60).then_some(u16::from(h) * 60 + u16::from(m))
}

fn valid_rate(n: f64) -> bool {
    (0.0..=1_000_000.).contains(&n)
}

impl RateWindow {
    fn valid(&self) -> bool {
        minutes(&self.start).is_some()
            && minutes(&self.end).is_some()
            && self.start != self.end
            && valid_rate(self.rate)
            && self.days.len() <= 7
            && self.days.iter().all(|d| (1..=7).contains(d))
            && self.models.iter().all(|id| valid_model_id(id))
    }

    fn active(&self, model: &str, time: BillingTime) -> bool {
        let Some((start, end)) = minutes(&self.start).zip(minutes(&self.end)) else {
            return false;
        };
        // An overnight window belongs to the day on which it began.
        let day = if start < end && (start..end).contains(&time.minute)
            || start > end && time.minute >= start
        {
            time.day
        } else if start > end && time.minute < end {
            if time.day == 1 { 7 } else { time.day - 1 }
        } else {
            return false;
        };
        (self.days.is_empty() || self.days.contains(&day))
            && (self.models.is_empty() || self.models.iter().any(|m| m == model))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct PriceTier {
    pub above: u64,
    pub prices: Prices,
}

pub struct Quote<'a> {
    pub prices: Prices,
    pub tiers: &'a [PriceTier],
    pub source: &'static str,
    pub multiplier: f64,
    claude_cache: bool,
}

impl Quote<'_> {
    pub(crate) fn manual(&self) -> bool {
        matches!(self.source, "override" | "provider")
    }

    pub fn for_input(&self, input: u64) -> Prices {
        self.tiers
            .iter()
            .rev()
            .find(|t| input > t.above)
            .map_or(self.prices, |tier| self.adjust(tier.prices))
    }

    pub(crate) fn adjust(&self, prices: Prices) -> Prices {
        let mut prices = prices.scaled(self.multiplier);
        if self.claude_cache && prices.cache_write_1h.is_none() {
            prices.cache_write_1h = Some(2. * prices.input);
        }
        prices
    }
}

impl Config {
    pub(super) fn validate_prices(&self) -> Result<()> {
        for (id, prices) in &self.model_prices {
            ensure!(
                valid_model_ref(id) && prices.valid(),
                "invalid token prices for {id:?}"
            );
        }
        for (id, tiers) in &self.model_price_tiers {
            ensure!(
                self.model_prices.contains_key(id)
                    && (1..=32).contains(&tiers.len())
                    && tiers.iter().all(|t| t.above > 0 && t.prices.valid())
                    && tiers.windows(2).all(|w| w[0].above < w[1].above),
                "{id}: expected a base price and up to 32 strictly increasing context tiers"
            );
        }
        for p in &self.providers {
            ensure!(
                p.price_rate.is_none_or(valid_rate)
                    && p.rate_windows.len() <= 64
                    && p.rate_windows.iter().all(RateWindow::valid),
                "{}: invalid price multiplier or UTC rate window",
                p.id
            );
        }
        Ok(())
    }

    fn base_price(&self, p: &Provider, model: &str) -> Option<Quote<'_>> {
        if !self.model_prices.is_empty() {
            for (name, source) in [(model, "override"), ("*", "provider")] {
                let key = format!("{}/{name}", p.id);
                if let Some(&prices) = self.model_prices.get(&key) {
                    return Some(Quote {
                        prices,
                        tiers: self.model_price_tiers.get(&key).map_or(&[], Vec::as_slice),
                        source,
                        multiplier: 1.,
                        claude_cache: false,
                    });
                }
            }
        }
        self.catalog_price(p, model)
    }

    pub fn catalog_price(&self, p: &Provider, model: &str) -> Option<Quote<'static>> {
        let catalog = p.catalog_ids();
        let original = p.original_id(model);
        let provider_price = p
            .catalog_specs
            .get(model)
            .and_then(|s| s.prices)
            .or_else(|| p.free_models.contains(model).then_some(Prices::default()));
        let (prices, tiers, source) =
            if matches!(catalog, "kimi-code-plan-global" | "kimi-code-plan-cn") {
                let api = match original {
                    "k3" | "k3-256k" => "kimi-k3",
                    "k3.1-pro" => "kimi-k3.1-pro",
                    "k3.1-pro-highspeed" => "kimi-k3.1-pro-highspeed",
                    "kimi-for-coding-highspeed" => "kimi-k2.7-code-highspeed",
                    "kimi-for-coding" => return None,
                    _ => original,
                };
                let (prices, tiers) = listed("moonshotai", api)?;
                (prices, tiers, "models.dev")
            } else if let Some(prices) = provider_price {
                (prices, &[][..], "catalog")
            } else if let Some((prices, tiers)) = catalog
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .find_map(|id| listed(id, original))
                .or_else(|| listed("", original))
            {
                (prices, tiers, "models.dev")
            } else {
                if self.model_same_as.is_empty() {
                    return None;
                }
                let alias = self.model_same_as.get(&format!("{}/{model}", p.id))?;
                let (prices, tiers) = listed("", alias)?;
                (prices, tiers, "same_as")
            };
        Some(Quote {
            prices,
            tiers,
            source,
            multiplier: 1.,
            claude_cache: false,
        })
    }

    /// Catalog exports carry the base tariff. A time-limited discount must not
    /// change discovery or permanently add a model to a free-only group.
    pub fn prices(&self, provider: &Provider, model: &str) -> Option<Prices> {
        self.base_price(provider, model).map(|q| q.prices)
    }

    pub(crate) fn free_model(&self, provider: &Provider, model: &str) -> bool {
        self.base_price(provider, model)
            .is_some_and(|q| q.prices.free() && q.tiers.iter().all(|t| t.prices.free()))
    }

    pub fn quote(&self, p: &Provider, model: &str, time: BillingTime) -> Option<Quote<'_>> {
        let mut q = self.base_price(p, model)?;
        q.multiplier = p.price_rate.unwrap_or(1.)
            * if p.rate_windows.is_empty() {
                crate::usage::deepseek_rate(p, p.original_id(model), time.day, time.minute)
            } else {
                p.rate_windows
                    .iter()
                    .find(|w| w.active(model, time))
                    .map_or(1., |w| w.rate)
            };
        q.claude_cache = p
            .original_id(model)
            .rsplit('/')
            .next()
            .is_some_and(|id| id.starts_with("claude-"))
            && !p.copilot();
        q.prices = q.adjust(q.prices);
        Some(q)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maker_prices_resolve_exact_ids_and_context_tiers_without_relay_tariffs() -> Result<()> {
        let cfg = Config::parse(
            r#"{"providers":[{"id":"relay","endpoints":{"chat":"https://example.org"},"models":["custom","gpt-6-astra-fast"]}],
            "model_same_as":{"relay/custom":"gpt-6-astra"},"model_prices":{"openai/gpt-6-astra":{"input":0,"output":0}}}"#,
        )?;
        let provider = &cfg.providers[0];
        let q = cfg.quote(provider, "custom", Default::default()).unwrap();
        assert_eq!(q.source, "same_as");
        assert_eq!(q.for_input(272000).input, 10.);
        assert_eq!(q.for_input(272001).input, 20.);
        assert!(cfg.prices(provider, "gpt-6-astra-fast").is_none());
        assert!(cfg.prices(provider, "unknown/gpt-6-astra").is_none());
        Ok(())
    }

    #[test]
    fn api_catalog_requires_an_exact_endpoint_and_plan_prices_are_not_free() -> Result<()> {
        let cfg = Config::parse(
            r#"{"providers":[{"id":"relay","endpoints":{"chat":"https://developer.amd.com.cn/radeon/api/v1/"},"models":["MiniCPM-V-4.7-1B"]}]}"#,
        )?;
        let mut p = cfg.providers[0].clone();
        let id = &p.models[0];
        assert!(cfg.free_model(&p, id));
        p.endpoints.chat.push_str("custom");
        assert!(cfg.prices(&p, id).is_none());
        p.endpoints.chat = "https://api.kimi.ai/coding/v1".into();
        assert!(cfg.prices(&p, "k3").is_none());
        p.catalog = "kimi-code-plan-global".into();
        p.free_models.insert("k3".into());
        assert_eq!(cfg.prices(&p, "k3").unwrap().input, 3.);
        assert!(cfg.prices(&p, "kimi-for-coding").is_none());
        Ok(())
    }

    #[test]
    fn copilot_uses_one_cache_rate_across_protocols_unless_overridden() -> Result<()> {
        let cfg = Config::parse(
            r#"{
            "providers":[{"id":"work","models":["claude-a","claude-b"],"endpoints":{"anthropic":"https://api.business.githubcopilot.com"}}],
            "model_prices":{"work/*":{"input":3,"output":12,"cache_write":4},
                "work/claude-b":{"input":3,"output":12,"cache_write":4,"cache_write_1h":7}},
            "model_price_tiers":{"work/*":[{"above":10,"prices":{"input":6,"output":24,"cache_write":8}}]}
        }"#,
        )?;
        let rate = |p: &Provider, model, size| {
            cfg.quote(p, model, Default::default())
                .unwrap()
                .for_input(size)
                .cache_write_1h
        };
        let mut p = cfg.providers[0].clone();
        assert_eq!(rate(&p, "claude-a", 11), None);
        assert_eq!(rate(&p, "claude-b", 10), Some(7.));
        p.endpoints.anthropic.clear();
        p.endpoints.responses = "https://API.GITHUBCOPILOT.COM:443/v1".into();
        assert_eq!(rate(&p, "claude-a", 10), None);
        p.endpoints.responses = "https://api.githubcopilot.com.example.org/v1".into();
        assert_eq!(rate(&p, "claude-a", 11), Some(12.));
        p.catalog = "private, github-copilot".into();
        assert_eq!(rate(&p, "claude-a", 11), None);
        Ok(())
    }

    #[test]
    fn vendor_windows_use_the_endpoint_and_respect_custom_schedules() -> Result<()> {
        let cfg = Config::parse(
            r#"{"providers":[{"id":"relay","endpoints":{"chat":"https://api.deepseek.com/v1"},"models":["deepseek-v4-pro"]}],
            "model_prices":{"relay/*":{"input":1,"output":2}}}"#,
        )?;
        let mut p = cfg.providers[0].clone();
        let rate = |p: &Provider, day, minute| {
            cfg.quote(p, "deepseek-v4-pro", BillingTime { day, minute })
                .unwrap()
                .multiplier
        };
        assert_eq!(rate(&p, 1, 60), 2.);
        assert_eq!(rate(&p, 5, 240), 1.);
        assert_eq!(rate(&p, 6, 360), 1.);
        p.endpoints.chat = "https://ollama.com/v1".into();
        assert_eq!(rate(&p, 3, 720), 1.);
        assert_eq!(rate(&p, 3, 1080), 0.5);
        p.rate_windows.push(RateWindow {
            start: "12:00".into(),
            end: "14:00".into(),
            rate: 1.25,
            days: vec![],
            models: vec![],
        });
        assert_eq!(rate(&p, 3, 720), 1.25);
        assert_eq!(rate(&p, 3, 1080), 1.);
        Ok(())
    }

    #[test]
    fn window_boundaries_and_model_scopes_do_not_leak_into_other_days_or_models() -> Result<()> {
        let cfg = Config::parse(
            r#"{"providers":[{"id":"p","endpoints":{"chat":"https://example.org"},
            "models":["m","x"],"price_rate":0.5,"rate_windows":[
                {"days":[7],"start":"22:00","end":"02:00","models":["m"],"rate":3},
                {"start":"01:00","end":"04:00","rate":2}]}],
            "model_prices":{"p/*":{"input":10,"output":2},"p/m":{"input":2,"output":3}},
            "model_price_tiers":{"p/m":[{"above":100,"prices":{"input":5,"output":8}}]}}"#,
        )?;
        let price = |model, day, minute, n| {
            cfg.quote(&cfg.providers[0], model, BillingTime { day, minute })
                .unwrap()
                .for_input(n)
                .input
        };
        assert_eq!(price("m", 7, 1320, 100), 3.);
        assert_eq!(price("m", 1, 119, 101), 7.5);
        assert_eq!(price("m", 1, 120, 101), 5.);
        assert_eq!(price("m", 1, 240, 100), 1.);
        assert_eq!(price("m", 2, 0, 100), 1.);
        assert_eq!(price("x", 1, 60, 101), 10.);
        let raw = cfg.to_json()?;
        for invalid in ["24:00", "2:00", "12:60", "22:00", "-1:00"] {
            assert!(Config::parse(&raw.replace("02:00", invalid)).is_err());
        }
        Ok(())
    }
}
