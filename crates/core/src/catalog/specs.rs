//! Catalog fields are hints. Local overrides remain independent of refreshes.
use crate::{json::unsigned, usage::Prices};
use nextjson::{NsonDeserialize, NsonSerialize, Value};

#[derive(Clone, Debug, Default, PartialEq, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct ModelSpec {
    #[njson(skip_serializing_if = "Option::is_none")]
    pub credits: Option<Box<CreditRate>>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub prices: Option<Prices>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub max_context_window: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub modalities: Option<Modalities>,
}

/// A plan's published charge per request is independent of token prices in USD.
#[derive(Clone, Copy, Debug, PartialEq, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct CreditRate {
    pub rate: f64,
    #[njson(default, alias = "rateWas")]
    pub rate_was: f64,
}

impl CreditRate {
    pub(crate) fn valid(&self) -> bool {
        [self.rate, self.rate_was]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.)
    }
}

#[derive(Clone, Debug, PartialEq, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct Modalities {
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    pub input: Vec<String>,
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<String>,
}

fn modality(s: &str) -> bool {
    matches!(s, "text" | "image" | "audio" | "video" | "pdf" | "file")
}

impl ModelSpec {
    pub(crate) fn valid(&self) -> bool {
        self.credits.as_deref().is_none_or(CreditRate::valid)
            && self.prices.is_none_or(Prices::valid)
            && self.context_window != Some(0)
            && self.max_context_window != Some(0)
            && self.max_output_tokens != Some(0)
            && self.modalities.as_ref().is_none_or(|m| {
                [&m.input, &m.output]
                    .iter()
                    .all(|values| values.len() <= 6 && values.iter().all(|s| modality(s)))
            })
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.credits = self.credits.take().or(other.credits);
        self.prices = self.prices.or(other.prices);
        self.context_window = self.context_window.or(other.context_window);
        self.max_context_window = self.max_context_window.or(other.max_context_window);
        self.max_output_tokens = self.max_output_tokens.or(other.max_output_tokens);
        self.modalities = self.modalities.take().or(other.modalities);
    }
}

impl super::Entry {
    pub(super) fn spec(&self) -> ModelSpec {
        let limit = |v: &Value| u32::try_from(unsigned(v)?).ok().filter(|n| *n > 0);
        let tokens = |keys: &[&str]| keys.iter().find_map(|k| self.extra.get(*k).and_then(limit));
        let media = |direction, name| {
            let mut result = Vec::new();
            let data = self
                .extra
                .get("modalities")
                .and_then(|m| m.get(direction).or_else(|| m.get(name)))
                .or_else(|| self.extra.get(name))
                .or_else(|| self.extra.get("architecture")?.get(name));
            if let Some(values) = data.and_then(Value::as_array) {
                for s in values
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| modality(s))
                {
                    if !result.iter().any(|v| v == s) {
                        result.push(s.to_owned());
                    }
                }
            }
            result
        };
        let input = media("input", "input_modalities");
        let output = media("output", "output_modalities");
        let free = self.free.as_ref().and_then(Value::as_bool) == Some(true);
        let rate = self
            .extra
            .get("rate")
            .and_then(Value::as_f64)
            .unwrap_or_default();
        let rate_was = self
            .extra
            .get("rateWas")
            .and_then(Value::as_f64)
            .unwrap_or_default();
        let credits = CreditRate {
            rate: if free { 0. } else { rate },
            rate_was,
        };
        ModelSpec {
            credits: (credits.valid() && (rate > 0. || free && rate_was > 0.))
                .then(|| Box::new(credits)),
            prices: self.extra.get("pricing").and_then(read_prices),
            context_window: tokens(&[
                "context_window",
                "context_length",
                "inputTokenLimit",
                "max_context_window",
            ]),
            max_context_window: tokens(&["max_context_window"]),
            max_output_tokens: tokens(&["max_output_tokens", "outputTokenLimit"]).or_else(|| {
                self.extra
                    .get("top_provider")?
                    .get("max_completion_tokens")
                    .and_then(limit)
            }),
            modalities: (!input.is_empty() || !output.is_empty())
                .then_some(Modalities { input, output }),
        }
    }
}

// Scale the decimal exponent before parsing, so a round trip through a relay
// doesn't turn a short rate such as 0.00000029 into a long binary approximation.
fn per_million(value: &Value) -> Option<f64> {
    let raw = match value.as_str() {
        Some(s) if s.len() <= 64 => s.to_owned(),
        None => value.as_f64()?.to_string(),
        _ => return None,
    };
    let (digits, exponent) = match raw.split_once(['e', 'E']) {
        Some((digits, exponent)) => (digits, exponent.parse::<i32>().ok()?),
        None => (raw.as_str(), 0),
    };
    if !digits.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    let rate = format!("{digits}e{}", exponent.checked_add(6)?)
        .parse::<f64>()
        .ok()?;
    if rate == 0.0 && digits.bytes().any(|c| matches!(c, b'1'..=b'9')) {
        return None;
    }
    (0.0..=1e9).contains(&rate).then_some(rate)
}

fn read_prices(data: &Value) -> Option<Prices> {
    let optional = |name: &str| match data.get(name) {
        None | Some(Value::Null) => Some(None),
        Some(v) => per_million(v).map(Some),
    };
    let rates = Prices {
        input: per_million(data.get("prompt")?)?,
        output: per_million(data.get("completion")?)?,
        cache_read: optional("input_cache_read")?,
        cache_write: optional("input_cache_write")?,
        cache_write_1h: optional("input_cache_write_1h")?,
    };
    // A non-token tariff cannot be represented by a zero token estimate.
    if rates.free()
        && data
            .as_object()?
            .values()
            .any(|v| !v.is_null() && per_million(v) != Some(0.0))
    {
        return None;
    }
    Some(rates)
}

#[derive(NsonSerialize)]
pub(crate) struct TokenRates {
    prompt: String,
    completion: String,
    #[njson(skip_serializing_if = "Option::is_none")]
    input_cache_read: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    input_cache_write: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    input_cache_write_1h: Option<String>,
}

fn per_token(rate: f64) -> String {
    if rate == 0.0 {
        return "0".into();
    }
    let amount = rate.to_string();
    let (whole, fraction) = amount.split_once('.').unwrap_or((&amount, ""));
    let digits = format!("{whole:0>7}{fraction}");
    let (dollars, decimals) = digits.split_at(whole.len().max(7) - 6);
    let decimals = decimals.trim_end_matches('0');
    if decimals.is_empty() {
        dollars.into()
    } else {
        format!("{dollars}.{decimals}")
    }
}

impl From<Prices> for TokenRates {
    fn from(p: Prices) -> Self {
        Self {
            prompt: per_token(p.input),
            completion: per_token(p.output),
            input_cache_read: p.cache_read.map(per_token),
            input_cache_write: p.cache_write.map(per_token),
            input_cache_write_1h: p.cache_write_1h.map(per_token),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn relay_rates_are_decimal_dollars_per_token() {
        for rate in [0.0, 0.00001, 0.29, 2.5, 1_000_000.0, 12_345_678.125, 1e9] {
            assert_eq!(per_million(&json!(per_token(rate))), Some(rate));
        }
        let rates =
            read_prices(&json!({"prompt":"2.9e-7","completion":0.000002,"input_cache_read":"0"}))
                .unwrap();
        assert_eq!(rates.input, 0.29);
        assert_eq!(
            json!(TokenRates::from(rates)),
            json!({"prompt":"0.00000029","completion":"0.000002","input_cache_read":"0"})
        );
        for bad in ["-1", "NaN", "1e-900", "1e20", "x", ""] {
            assert!(read_prices(&json!({"prompt":"0","completion":bad})).is_none());
        }
        assert!(read_prices(&json!({"prompt":"0","completion":"0","request":"0.01"})).is_none());
        assert!(read_prices(&json!({"prompt":"0"})).is_none());
    }
}
