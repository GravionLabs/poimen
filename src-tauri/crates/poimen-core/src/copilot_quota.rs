//! The Copilot premium request quota as a limit source (ADR 0033, #1514): `copilot_internal/user`
//! of GitHub, asked with the token of `gh auth token`. The token is kept in memory for [`TOKEN_TTL`]
//! ([`TokenCache`]), handed to `curl` through its standard input and never written to disk, logged
//! or part of an error text.
//!
//! The endpoint is not documented, so anything unexpected is an error and never a guessed window.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use jiff::civil::Date;
use serde_json::Value;

use crate::github::{Runner, SystemRunner};
use crate::usage::{COPILOT_WINDOW, Window, curl_get};

/// The endpoint of the quota.
pub const URL: &str = "https://api.github.com/copilot_internal/user";

/// How long a token is reused before `gh` is asked again.
pub const TOKEN_TTL: Duration = Duration::from_secs(3600);

/// Where the token and the answer come from; faked in tests.
pub trait Source {
    /// The token of the `gh` login; the error text never has it.
    fn token(&self) -> Result<String, String>;
    /// `GET` of [`URL`] with `token`; the body of a success, else a text without the token.
    fn fetch(&self, token: &str) -> Result<String, String>;
}

/// `gh` and `curl`.
pub struct System;

impl Source for System {
    fn token(&self) -> Result<String, String> {
        token_from(&SystemRunner)
    }

    fn fetch(&self, token: &str) -> Result<String, String> {
        curl_get(
            URL,
            &[
                &format!("Authorization: token {token}"),
                "Accept: application/json",
            ],
        )
    }
}

fn token_from(gh: &dyn Runner) -> Result<String, String> {
    let args = ["auth", "token", "--hostname", "github.com"].map(str::to_owned);
    let out = gh.gh(&args).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "gh is not installed".to_owned(),
        _ => format!("gh auth token failed: {e}"),
    })?;
    let token = out.stdout.trim();
    if out.code != Some(0) || token.is_empty() {
        return Err("gh has no GitHub login (run `gh auth login`)".into());
    }
    Ok(token.to_owned())
}

/// The token of the last read, in memory only, and when it was read.
#[derive(Default)]
pub struct TokenCache(Mutex<Option<(String, Instant)>>);

impl TokenCache {
    /// The kept token while it is younger than [`TOKEN_TTL`] at `now`, else a new one of `source`.
    fn get(&self, source: &dyn Source, now: Instant) -> Result<String, String> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((token, read)) = kept.as_ref()
            && now.saturating_duration_since(*read) < TOKEN_TTL
        {
            return Ok(token.clone());
        }
        *kept = None;
        let token = source.token()?;
        *kept = Some((token.clone(), now));
        Ok(token)
    }

    fn clear(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Asks the endpoint with the token of `cache`. After a 401 the token is read again and the request
/// made once more.
pub fn windows(
    source: &dyn Source,
    cache: &TokenCache,
    now: Instant,
) -> Result<Vec<Window>, String> {
    let mut answer = source.fetch(&cache.get(source, now)?);
    if answer.as_ref().is_err_and(|e| is_unauthorized(e)) {
        cache.clear();
        answer = source.fetch(&cache.get(source, now)?);
    }
    parse(&answer?)
}

/// Whether the error of [`Source::fetch`] is a 401, as `curl --fail` names it.
fn is_unauthorized(error: &str) -> bool {
    error.contains("returned error: 401")
}

/// The `premium_interactions` snapshot as the window `premium_monthly`; no window for an unlimited
/// quota.
pub fn parse(body: &str) -> Result<Vec<Window>, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| "the Copilot answer is not JSON".to_owned())?;
    let quota = value
        .pointer("/quota_snapshots/premium_interactions")
        .and_then(Value::as_object)
        .ok_or("the Copilot answer has no premium request quota")?;
    match quota.get("unlimited").and_then(Value::as_bool) {
        Some(true) => return Ok(Vec::new()),
        Some(false) => {}
        None => return Err("the Copilot answer does not say whether the quota is limited".into()),
    }
    let number = |key: &str| {
        quota
            .get(key)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("the Copilot answer has no `{key}`"))
    };
    let (entitlement, remaining) = (number("entitlement")?, number("remaining")?);
    // A plan without premium requests answers 0 of 0: neither empty nor used up.
    if entitlement <= 0.0 {
        return Err("the Copilot plan has no premium request quota".into());
    }
    // The answer has a date; the quota resets at its start in UTC.
    let resets = value
        .get("quota_reset_date")
        .and_then(Value::as_str)
        .and_then(|d| d.parse::<Date>().ok())
        .ok_or("the Copilot answer has no `quota_reset_date`")?;
    Ok(vec![Window {
        label: COPILOT_WINDOW.1.to_owned(),
        used_percent: Some(((1.0 - remaining / entitlement) * 100.0).clamp(0.0, 100.0)),
        resets_at: Some(format!("{resets}T00:00:00Z")),
    }])
}

#[cfg(test)]
#[path = "copilot_quota_tests.rs"]
mod tests;
