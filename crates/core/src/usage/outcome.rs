//! Protocol metadata shared by the local route display and usage ledger.
//! Untrusted strings from request and response bodies must stay out of both.
use nextjson::Value;

macro_rules! words {
    ($s:expr, $($word:literal),+ $(,)?) => {
        match $s.trim() {
            $($word => Some($word),)+
            _ => None,
        }
    };
}

pub(crate) fn tier(s: &str) -> Option<&'static str> {
    words!(
        s,
        "auto",
        "default",
        "flex",
        "priority",
        "fast",
        "ultrafast",
        "standard",
        "standard_only",
        "batch",
        "scale"
    )
}

fn stop(s: &str) -> Option<&'static str> {
    words!(
        s,
        "stop",
        "length",
        "content_filter",
        "tool_calls",
        "function_call",
        "error",
        "end_turn",
        "max_tokens",
        "stop_sequence",
        "tool_use",
        "pause_turn",
        "refusal",
        "model_context_window_exceeded",
        "completed",
        "incomplete",
        "failed",
        "cancelled",
        "STOP",
        "MAX_TOKENS",
        "SAFETY",
        "RECITATION",
        "LANGUAGE",
        "OTHER",
        "BLOCKLIST",
        "PROHIBITED_CONTENT",
        "SPII",
        "MALFORMED_FUNCTION_CALL",
        "UNEXPECTED_TOOL_CALL",
        "IMAGE_SAFETY",
        "IMAGE_PROHIBITED_CONTENT",
        "IMAGE_RECITATION",
        "IMAGE_OTHER",
        "NO_IMAGE",
        "TOO_MANY_TOOL_CALLS",
        "MODEL_ARMOR",
    )
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Reported {
    pub rounds: Vec<super::tokens::PricedRound>,
    pub web_searches: u64,
    pub page_reads: u64,
    pub model: Option<super::tokens::ServedModel>,
    pub credits: Option<f64>,
    pub tier: Option<&'static str>,
    pub stop: Option<&'static str>,
}

impl Reported {
    pub fn read(&mut self, body: &Value, ambiguous_tier: bool) {
        super::web::snapshot(body, self);
        let response = body.get("response");
        // Streamed usage is a cumulative snapshot. A stated zero is distinct
        // from a reply that gives no credit figure at all.
        if let Some(value) = body
            .pointer("/usage/credit")
            .or_else(|| body.pointer("/message/usage/credit"))
            .or_else(|| body.pointer("/response/usage/credit"))
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.)
        {
            self.credits = Some(value);
        }
        if let Some(value) = [
            body.get("service_tier"),
            response.and_then(|r| r.get("service_tier")),
            body.pointer("/usage/service_tier"),
            body.pointer("/message/usage/service_tier"),
        ]
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().and_then(tier))
        // Ignore ambiguous reports as they arrive. A late default must not
        // erase a definitive tier from an earlier stream event.
        .find(|v| !ambiguous_tier || !matches!(*v, "auto" | "default"))
        {
            self.tier = Some(value);
        }
        let reason = body
            .pointer("/choices/0/finish_reason")
            .or_else(|| body.get("stop_reason"))
            .or_else(|| body.pointer("/delta/stop_reason"))
            .or_else(|| body.pointer("/candidates/0/finishReason"))
            .or_else(|| body.pointer("/promptFeedback/blockReason"))
            .or_else(|| {
                response.unwrap_or(body).get("status").filter(|v| {
                    matches!(
                        v.as_str(),
                        Some("completed" | "failed" | "incomplete" | "cancelled")
                    )
                })
            });
        if let Some(value) = reason.and_then(Value::as_str).and_then(stop) {
            self.stop = Some(value);
        }
    }
}
