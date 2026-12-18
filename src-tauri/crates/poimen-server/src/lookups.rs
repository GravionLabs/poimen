//! Small helpers of the request handlers.

use serde_json::{Value, json};

use poimen_protocol::ErrorCode;

use crate::{Inner, TerminalEntry, not_found};

pub(crate) fn terminal_mut<'a>(
    inner: &'a mut Inner,
    id: &str,
) -> Result<&'a mut TerminalEntry, (ErrorCode, String)> {
    inner
        .terminals
        .iter_mut()
        .find(|t| t.info.id == id)
        .ok_or_else(|| not_found("terminal", id))
}

pub(crate) fn invalid(message: impl Into<String>) -> (ErrorCode, String) {
    (ErrorCode::InvalidParams, message.into())
}

pub(crate) fn tab_json(inner: &Inner, tab_id: &str) -> Value {
    json!(inner.layout.tab(tab_id).ok())
}

pub(crate) fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
