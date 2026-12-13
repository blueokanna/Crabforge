use courierust::courierust_http::{HeaderMap, HeaderValue};
use std::borrow::Cow;

#[derive(Clone)]
pub(super) struct Caller<'a> {
    pub access: std::sync::Arc<super::keys::Access>,
    partition: Option<String>,
    pub agent: Option<Cow<'static, str>>,
    pub session: Option<&'a str>,
    pub native_session: Option<&'a str>,
    pub tool_policy: Option<super::mcp::Policy<'a>>,
    /// Sequential tool calls inside an admitted conversation share its slot.
    pub tool_permit: Option<&'a std::sync::Arc<tokio::sync::OwnedSemaphorePermit>>,
    pub vision_opening: Option<&'a [u8; 32]>,
}

impl<'a> Caller<'a> {
    pub fn new(
        agent: Option<&'static str>,
        headers: &'a HeaderMap,
        access: std::sync::Arc<super::keys::Access>,
    ) -> Self {
        let id = |name: &str| {
            let value = headers.get(name)?.to_str().ok()?.trim();
            // HTTP text header values are ASCII, so the byte bound is a character boundary.
            (!value.is_empty()).then(|| &value[..value.len().min(128)])
        };
        let native_session = [
            "x-opencode-session",
            "x-opencode-session-id",
            "x-session-affinity",
            "x-session-id",
            "session_id",
            "session-id",
            "x-claude-code-session-id",
            "x-conversation-id",
            "x-deepseek-harness-session-id",
        ]
        .into_iter()
        .find_map(id);
        let session = id("x-crabforge-session")
            .or_else(|| id("x-magpie-session"))
            .or(native_session);
        Self {
            partition: session
                .filter(|_| !access.local_owner())
                .map(|id| format!("{}\0{id}", access.id)),
            access,
            agent: agent
                .map(Cow::Borrowed)
                .or_else(|| crate::agents::client_name(headers.get("user-agent")?.to_str().ok()?)),
            session,
            native_session,
            tool_policy: None,
            tool_permit: None,
            vision_opening: None,
        }
    }

    pub fn affinity(&self) -> Option<&str> {
        self.session
            .map(|session| self.partition.as_deref().unwrap_or(session))
    }

    pub fn set_response_headers(&self, headers: &mut HeaderMap) {
        if let Some(id) = self.session {
            let value = HeaderValue::from_bytes(id.as_bytes()).expect("validated session header");
            headers.insert("x-crabforge-session".into(), value);
        }
    }
}
