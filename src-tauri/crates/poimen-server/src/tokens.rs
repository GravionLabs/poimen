//! Tokens per terminal: `terminal.report_tokens`, `terminal.clear_tokens` and their event.

use std::time::{Duration, Instant};

use poimen_protocol::{
    self as proto, Event, TerminalClearTokens, TerminalReportTokens, TerminalStatus,
};
use serde_json::json;

use crate::{ApiResult, Shared, TerminalEntry, invalid, lock, terminal_mut};

pub(crate) struct TokenEntry {
    pub(crate) name: String,
    pub(crate) source: String,
    pub(crate) expires: Option<Instant>,
}

pub(crate) fn tokens_changed(shared: &Shared, entry: &TerminalEntry) {
    shared.publish(Event::TerminalTokensChanged {
        terminal_id: entry.info.id.clone(),
        tokens: entry.info.tokens.clone(),
    });
}

/// Sets and removes the tokens of one source (herdr's `pane report-metadata` semantics: names per
/// [`proto::valid_token_name`], at most [`proto::MAX_TOKENS_PER_REPORT`], a TTL per report).
/// The event is published only when the visible tokens changed.
pub(crate) fn terminal_report_tokens(shared: &Shared, p: TerminalReportTokens) -> ApiResult {
    if p.source.trim().is_empty() {
        return Err(invalid("source must not be empty"));
    }
    if p.tokens.len() > proto::MAX_TOKENS_PER_REPORT {
        return Err(invalid(format!(
            "at most {} tokens per report",
            proto::MAX_TOKENS_PER_REPORT
        )));
    }
    if let Some(name) = p.tokens.keys().find(|n| !proto::valid_token_name(n)) {
        return Err(invalid(format!(
            "invalid token name {name:?}: 1 to {} ASCII letters, digits, _ or -",
            proto::MAX_TOKEN_NAME
        )));
    }
    if p.ttl_s == Some(0) {
        return Err(invalid("ttl_s must be above 0"));
    }
    let now = Instant::now();
    let expires = p.ttl_s.map(|s| now + Duration::from_secs(s));
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    if entry.info.status == TerminalStatus::Exited {
        return Ok(json!({ "accepted": true }));
    }
    let before = entry.info.tokens.clone();
    entry.expire_tokens(now);
    for (name, value) in p.tokens {
        entry.tokens.retain(|t| t.name != name);
        match value {
            Some(value) => {
                entry.info.tokens.insert(name.clone(), value);
                entry.tokens.push(TokenEntry {
                    name,
                    source: p.source.clone(),
                    expires,
                });
            }
            None => {
                entry.info.tokens.remove(&name);
            }
        }
    }
    if entry.info.tokens != before {
        tokens_changed(shared, entry);
    }
    // Also an unchanged value may have a new owner or TTL.
    shared.persist(&inner);
    Ok(json!({ "accepted": true }))
}

/// Removes every token the source set on the terminal.
pub(crate) fn terminal_clear_tokens(shared: &Shared, p: TerminalClearTokens) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    let info = &mut entry.info;
    let before = entry.tokens.len();
    entry.tokens.retain(|t| {
        let keep = t.source != p.source;
        if !keep {
            info.tokens.remove(&t.name);
        }
        keep
    });
    let cleared = before - entry.tokens.len();
    if cleared > 0 {
        tokens_changed(shared, entry);
        shared.persist(&inner);
    }
    Ok(json!({ "cleared": cleared }))
}

impl Shared {
    /// Expires the tokens whose TTL is up and tells the subscribers.
    pub(crate) fn expire_tokens(&self) {
        let now = Instant::now();
        let mut inner = lock(&self.inner);
        let mut changed = false;
        for entry in &mut inner.terminals {
            if entry.expire_tokens(now) {
                changed = true;
                self.publish(Event::TerminalTokensChanged {
                    terminal_id: entry.info.id.clone(),
                    tokens: entry.info.tokens.clone(),
                });
            }
        }
        if changed {
            self.persist(&inner);
        }
    }
}
