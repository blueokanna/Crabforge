//! Portable usage contains no account, key, prompt, host, session, request
//! body, error text or native path. Project both directions through this type.
use super::super::{BodyError, MAX_DAY, MAX_ROW, Row, Tokens, visit_at};
use anyhow::{Context, Result, ensure};
use jiff::{Timestamp, civil::Date};
use nextjson::{Decoder, NsonDeserialize, NsonSerialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};

#[derive(Default, NsonSerialize, NsonDeserialize)]
#[njson(default)]
pub(super) struct Call {
    t: String,
    agent: String,
    provider: String,
    model: String,
    status: u16,
    ms: u64,
    tries: u32,
    handed_on: bool,
    #[njson(rename = "in")]
    input: u64,
    out: u64,
    cache_read: u64,
    cache_write: u64,
    cache_write_1h: u64,
    reasoning: u64,
    #[njson(skip_serializing_if = "Option::is_none")]
    cost: Option<f64>,
    #[njson(skip_serializing_if = "Option::is_none")]
    credits: Option<f64>,
    #[njson(skip_serializing_if = "String::is_empty")]
    source: String,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub rid: String,
    #[njson(skip_serializing_if = "Option::is_none")]
    crabforge_measured: Option<bool>,
    #[njson(skip_serializing_if = "Option::is_none")]
    crabforge_error: Option<BodyError>,
    web_searches: u64,
    page_reads: u64,
    swapped: bool,
}

pub(super) fn label(value: &str) -> bool {
    value.len() <= 256
        && !value.is_empty()
        && !value.contains(['@', '\\', '?', '#', '%', '|'])
        && !value.contains("://")
        && !value.starts_with(['/', '~'])
        && !value.chars().any(char::is_control)
        && !crate::redaction::contains_sensitive_text(value)
}

impl Call {
    fn project(row: Row) -> Result<Self> {
        let tokens = row.tokens.unwrap_or_default();
        Ok(Self {
            t: Timestamp::from_second(row.at.try_into()?)?.to_string(),
            provider: row.provider,
            model: row.upstream_model,
            agent: row.agent.filter(|s| label(s)).unwrap_or_default(),
            status: row.status,
            ms: row.elapsed_ms,
            tries: row.tries.max(if row.retried { 2 } else { 1 }),
            handed_on: row.handed_on,
            // Magpie's input excludes both cache operations. Crabforge's input includes them.
            input: tokens
                .input
                .unwrap_or_default()
                .saturating_sub(tokens.cache_read)
                .saturating_sub(tokens.cache_write),
            out: tokens.output.unwrap_or_default(),
            cache_read: tokens.cache_read,
            cache_write: tokens.cache_write,
            cache_write_1h: tokens.cache_write_1h,
            reasoning: tokens.reasoning,
            cost: tokens.estimated_usd,
            credits: row.credits,
            crabforge_measured: Some(row.tokens.is_some()),
            crabforge_error: row.body_error,
            web_searches: row.web_searches,
            page_reads: row.page_reads,
            swapped: row.swapped,
            ..Default::default()
        })
    }

    pub fn rank(&self) -> (f64, u64) {
        (
            self.cost.unwrap_or_default(),
            self.input
                .saturating_add(self.out)
                .saturating_add(self.cache_read)
                .saturating_add(self.cache_write),
        )
    }

    pub fn into_row(self) -> Row {
        Row {
            provider: self.provider,
            upstream_model: self.model,
            agent: (!self.agent.is_empty()).then_some(self.agent),
            status: self.status,
            retried: self.tries > 1,
            handed_on: self.handed_on,
            credits: self.credits,
            body_error: self.crabforge_error,
            web_searches: self.web_searches,
            page_reads: self.page_reads,
            swapped: self.swapped,
            tokens: self.crabforge_measured.unwrap_or(true).then_some(Tokens {
                input: Some(
                    self.input
                        .saturating_add(self.cache_read)
                        .saturating_add(self.cache_write),
                ),
                output: Some(self.out),
                cache_read: self.cache_read,
                cache_write: self.cache_write,
                cache_write_1h: self.cache_write_1h,
                reasoning: self.reasoning,
                estimated_usd: self.cost,
            }),
            ..Default::default()
        }
    }
}

pub(super) fn own(
    root: &Path,
    date: Date,
    device: &str,
    providers: &BTreeSet<&str>,
) -> Result<Option<Vec<u8>>> {
    let mut plain =
        format!(r#"{{"computer":"{device}","name":"{device}","day":"{date}","calls":["#)
            .into_bytes();
    let mut any = false;
    let invalid = visit_at(root, date, 1, |_, row, _| {
        if !row.shareable
            || !providers.contains(row.provider.as_str())
            || !label(&row.upstream_model)
        {
            return Ok(());
        }
        if any {
            plain.push(b',');
        }
        any = true;
        let call = Call::project(row)?;
        let bytes = nextjson::to_vec(&call).map_err(anyhow::Error::msg)?;
        ensure!(
            bytes.len() <= MAX_ROW as usize && plain.len() + bytes.len() + 2 <= MAX_DAY as usize,
            "usage day too large"
        );
        plain.extend(bytes);
        Ok(())
    })?;
    ensure!(invalid == 0, "incomplete usage records for {date}");
    plain.extend(b"]}");
    Ok(any.then_some(plain))
}

// Stream one row at a time. Do not allocate an unrestricted JSON tree for a
// whole day, or cache the server's unknown fields and raw request identifiers.
pub(super) fn normalize(bytes: &[u8], device: &str, date: Date) -> Result<Vec<u8>> {
    let mut decoder = Decoder::new(bytes);
    let mut seen = BTreeSet::new();
    let mut output = Vec::new();
    let invalid = |_| anyhow::anyhow!("invalid shared usage JSON");
    decoder.begin_object().map_err(invalid)?;
    while let Some(key) = decoder.object_key().map_err(invalid)? {
        ensure!(
            seen.len() < 64 && seen.insert(key.to_string()),
            "ambiguous usage day"
        );
        match key.as_ref() {
            "calls" | "served" => {
                decoder.begin_array().map_err(invalid)?;
                while decoder.array_has_more().map_err(invalid)? {
                    let start = decoder.save().pos();
                    decoder.skip_value().map_err(invalid)?;
                    let row = &bytes[start..decoder.save().pos()];
                    ensure!(
                        row.len() <= MAX_ROW as usize,
                        "oversized shared usage record"
                    );
                    let data = if key == "served" {
                        let id: String = nextjson::from_slice(row).map_err(invalid)?;
                        ensure!(
                            !id.is_empty() && id.len() <= 1024,
                            "invalid served identifier"
                        );
                        format!("-{}", hex::encode(Sha256::digest(id))).into_bytes()
                    } else {
                        let value =
                            crate::json::unique_object(row).context("ambiguous usage record")?;
                        let failed = value
                            .get("err")
                            .and_then(nextjson::Value::as_str)
                            .is_some_and(|s| !s.is_empty());
                        let mut call: Call = nextjson::from_value(value).map_err(invalid)?;
                        let at = call.t.parse::<Timestamp>()?;
                        let utc = jiff::tz::TimeZone::UTC.to_datetime(at).date();
                        ensure!(
                            utc >= date.yesterday()?
                                && utc <= date.tomorrow()?
                                && call.cache_write_1h <= call.cache_write
                                && [call.cost, call.credits]
                                    .into_iter()
                                    .flatten()
                                    .all(|n| n.is_finite() && (0.0..=1e18).contains(&n)),
                            "invalid shared usage measurement"
                        );
                        call.t.clear();
                        if !label(&call.agent) {
                            call.agent.clear();
                        }
                        if !label(&call.provider) {
                            call.provider = "unknown".into();
                        }
                        if !label(&call.model) {
                            call.model = "unknown".into();
                        }
                        if failed && call.crabforge_error.is_none() {
                            call.crabforge_error = Some(BodyError::Failed);
                        }
                        if call.source == "reported" && !call.rid.is_empty() {
                            ensure!(call.rid.len() <= 1024, "invalid reported identifier");
                            call.rid = hex::encode(Sha256::digest(&call.rid));
                        } else {
                            call.rid.clear();
                        }
                        call.source.clear();
                        nextjson::to_vec(&call).map_err(invalid)?
                    };
                    ensure!(
                        output.len() + data.len() < MAX_DAY as usize,
                        "shared usage projection too large"
                    );
                    output.extend(data);
                    output.push(b'\n');
                    if !decoder.array_entry_sep().map_err(invalid)? {
                        break;
                    }
                }
                decoder.end_array().map_err(invalid)?;
            }
            _ => {
                let start = decoder.save().pos();
                decoder.skip_value().map_err(invalid)?;
                if matches!(key.as_ref(), "computer" | "day") {
                    let value = nextjson::from_slice::<String>(&bytes[start..decoder.save().pos()])
                        .map_err(invalid)?;
                    ensure!(
                        if key == "computer" {
                            value == device
                        } else {
                            value == date.to_string()
                        },
                        "usage file does not match its device and date"
                    );
                }
            }
        }
        if !decoder.object_entry_sep().map_err(invalid)? {
            break;
        }
    }
    decoder.end_object().map_err(invalid)?;
    ensure!(
        bytes[decoder.save().pos()..].trim_ascii().is_empty()
            && ["computer", "day", "calls"]
                .iter()
                .all(|k| seen.contains(*k)),
        "invalid usage day"
    );
    Ok(output)
}
