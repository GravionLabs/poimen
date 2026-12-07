//! The Copilot premium request quota as a limit source (ADR 0033, #1514): `copilot_internal/user`
//! of GitHub, asked with the token of `gh auth token`. The token is read at each request, handed to
//! `curl` through its standard input and never stored, logged or part of an error text.
//!
//! The endpoint is not documented, so anything unexpected is an error and never a guessed window.

use jiff::civil::Date;
use serde_json::Value;

use crate::github::{Runner, SystemRunner};
use crate::usage::{COPILOT_WINDOW, Window, curl_get};

/// The endpoint of the quota.
pub const URL: &str = "https://api.github.com/copilot_internal/user";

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

/// Reads the token and asks the endpoint.
pub fn windows(source: &dyn Source) -> Result<Vec<Window>, String> {
    let token = source.token()?;
    parse(&source.fetch(&token)?)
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
