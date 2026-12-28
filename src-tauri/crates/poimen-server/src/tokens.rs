//! Tokens per terminal: `terminal.report_tokens`, `terminal.clear_tokens` and their event.
//!
//! The rules are a value ([`Tokens`]) that takes the time as an argument and does no I/O. The
//! functions with `Shared` only take the lock, call the rule, publish and persist.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use poimen_protocol::{
    self as proto, Event, TerminalClearTokens, TerminalReportTokens, TerminalStatus,
};
use serde_json::json;

use crate::{ApiResult, Shared, TerminalEntry, invalid, lock, terminal_mut};

/// One token with its owner: the name, the value, the source that set it and when it ends.
#[derive(Debug, Clone)]
pub(crate) struct TokenEntry {
    pub(crate) name: String,
    pub(crate) value: String,
    pub(crate) source: String,
    pub(crate) expires: Option<Instant>,
}

/// The tokens of one terminal with their owners. A name has at most one owner.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tokens {
    owned: Vec<TokenEntry>,
}

impl Tokens {
    /// Sets the token, replacing any token of the same name and its owner.
    pub(crate) fn push(&mut self, token: TokenEntry) {
        self.owned.retain(|t| t.name != token.name);
        self.owned.push(token);
    }

    /// The visible name-to-value view (`info.tokens`).
    pub(crate) fn visible(&self) -> BTreeMap<String, String> {
        self.owned
            .iter()
            .map(|t| (t.name.clone(), t.value.clone()))
            .collect()
    }

    /// Every token with its owner, for the store.
    pub(crate) fn owned(&self) -> &[TokenEntry] {
        &self.owned
    }

    /// Drops the tokens whose time is up; true when any went.
    pub(crate) fn expire(&mut self, now: Instant) -> bool {
        let before = self.owned.len();
        self.owned.retain(|t| t.expires.is_none_or(|at| at > now));
        self.owned.len() != before
    }

    /// Drops the expired tokens, then sets (`Some`) or removes (`None`) each named token for
    /// `source`; a TTL applies to all of them. True when the visible tokens changed.
    pub(crate) fn report(
        &mut self,
        now: Instant,
        source: &str,
        changes: BTreeMap<String, Option<String>>,
        ttl_s: Option<u64>,
    ) -> bool {
        let before = self.visible();
        self.expire(now);
        let expires = ttl_s.map(|s| now + Duration::from_secs(s));
        for (name, value) in changes {
            match value {
                Some(value) => self.push(TokenEntry {
                    name,
                    value,
                    source: source.to_owned(),
                    expires,
                }),
                None => self.owned.retain(|t| t.name != name),
            }
        }
        self.visible() != before
    }

    /// Removes every token `source` owns; the number removed.
    pub(crate) fn clear(&mut self, source: &str) -> usize {
        let before = self.owned.len();
        self.owned.retain(|t| t.source != source);
        before - self.owned.len()
    }
}

/// The refusal of a report's input, with the text the client gets; `Ok` when it is accepted.
/// The checks are in this order, and the first failing one is the reason.
pub(crate) fn check_report(
    source: &str,
    tokens: &BTreeMap<String, Option<String>>,
    ttl_s: Option<u64>,
) -> Result<(), String> {
    if source.trim().is_empty() {
        return Err("source must not be empty".to_owned());
    }
    if tokens.len() > proto::MAX_TOKENS_PER_REPORT {
        return Err(format!(
            "at most {} tokens per report",
            proto::MAX_TOKENS_PER_REPORT
        ));
    }
    if let Some(name) = tokens.keys().find(|n| !proto::valid_token_name(n)) {
        return Err(format!(
            "invalid token name {name:?}: 1 to {} ASCII letters, digits, _ or -",
            proto::MAX_TOKEN_NAME
        ));
    }
    if ttl_s == Some(0) {
        return Err("ttl_s must be above 0".to_owned());
    }
    Ok(())
}

impl TerminalEntry {
    /// Sets or removes tokens and brings the visible view along; true when it changed.
    pub(crate) fn report_tokens(
        &mut self,
        now: Instant,
        source: &str,
        changes: BTreeMap<String, Option<String>>,
        ttl_s: Option<u64>,
    ) -> bool {
        let changed = self.tokens.report(now, source, changes, ttl_s);
        self.sync_tokens();
        changed
    }

    /// Drops the expired tokens; true when any went.
    pub(crate) fn expire_tokens(&mut self, now: Instant) -> bool {
        let changed = self.tokens.expire(now);
        self.sync_tokens();
        changed
    }

    /// Removes the tokens `source` owns; the number removed.
    pub(crate) fn clear_tokens(&mut self, source: &str) -> usize {
        let cleared = self.tokens.clear(source);
        self.sync_tokens();
        cleared
    }

    /// `info.tokens` is the visible view of the owned tokens; it is set after every change.
    pub(crate) fn sync_tokens(&mut self) {
        self.info.tokens = self.tokens.visible();
    }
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
    check_report(&p.source, &p.tokens, p.ttl_s).map_err(invalid)?;
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    if entry.info.status == TerminalStatus::Exited {
        return Ok(json!({ "accepted": true }));
    }
    if entry.report_tokens(Instant::now(), &p.source, p.tokens, p.ttl_s) {
        tokens_changed(shared, entry);
    }
    // Persisted also when the value is unchanged: it may have a new owner or TTL.
    shared.persist(&inner);
    Ok(json!({ "accepted": true }))
}

/// Removes every token the source set on the terminal.
pub(crate) fn terminal_clear_tokens(shared: &Shared, p: TerminalClearTokens) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    let cleared = entry.clear_tokens(&p.source);
    if cleared > 0 {
        tokens_changed(shared, entry);
        shared.persist(&inner);
    }
    Ok(json!({ "cleared": cleared }))
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tests;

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
