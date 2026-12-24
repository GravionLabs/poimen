//! `limit_state` (ADR 0033, #1513) and `poimen limits`: what runs poimen did not start ask before
//! they start work. Read-only: the readings of `limits.get`, and per account what the start gate
//! of #1510 says about them.

use std::path::Path;

use poimen_client::protocol::{
    AccountLimits, CLAUDE_AGENT, COPILOT_AGENT, DEFAULT_ACCOUNT, ErrorCode, LimitReading,
    LimitsSnapshot,
};
use poimen_client::{Client, ClientError};
use poimen_core::limit_gate::{self, Thresholds};
use poimen_core::{accounts, settings};
use serde_json::{Value, json};

use super::{Env, Fail, runs};

pub(super) fn tool() -> Value {
    json!({
        "name": "limit_state",
        "description": "The usage limits of the agent accounts. Call it before you start work on an account, or after a refused `start_agent`, to learn how long to wait. Per account: `agent`, `account` (`default` is the default login), `windows` (`window`, `utilization` 0 to 1, `resetsAt`, `readAt` in milliseconds since the epoch) and `gated`: true when no new agent of the account may start (then `gate` names the `window` and its `resetsAt`; of several the one that resets last), false below the thresholds, or \"unknown\" with `error` when there is no valid reading (none, a failed one, older than 30 minutes). A read tool: no confirmation.",
        "inputSchema": {"type": "object", "properties": {
            "account": {"type": "string", "description": "Only the accounts of this name; all when absent."}
        }, "additionalProperties": false},
    })
}

pub(super) fn limit_state(client: &Client, env: &Env, args: &Value) -> Result<Value, Fail> {
    runs::only_keys(args, &["account"])?;
    let account = match args.get("account") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name.as_str()),
        Some(_) => return Err(Fail::Tool("account must be a string".into())),
    };
    state(client, env.home.as_deref(), account).map_err(Fail::Tool)
}

/// `{"accounts": [..]}` of the server of `client`, judged by the settings below `home`.
pub(crate) fn state(
    client: &Client,
    home: Option<&Path>,
    account: Option<&str>,
) -> Result<Value, String> {
    let snapshot = read(client)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let thresholds = limit_gate::thresholds_in(home);
    let mut known = known(home, &snapshot);
    if let Some(name) = account {
        if !known.iter().any(|(_, n)| n == name) {
            let mut names: Vec<&str> = known.iter().map(|(_, n)| n.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            return Err(format!(
                "no account `{name}`; the accounts are: {}",
                names.join(", ")
            ));
        }
        known.retain(|(_, n)| n == name);
    }
    let list: Vec<Value> = known
        .iter()
        .map(|(agent, name)| {
            let found = snapshot.find(agent, name);
            entry(agent, name, found, &thresholds, now)
        })
        .collect();
    Ok(json!({"accounts": list}))
}

fn read(client: &Client) -> Result<LimitsSnapshot, String> {
    let value = client.request("limits.get", json!({})).map_err(|e| {
        let unknown = matches!(
            e,
            ClientError::Server {
                code: ErrorCode::UnknownMethod,
                ..
            }
        );
        if !unknown {
            return format!("poimen-server: {e}");
        }
        let version = client
            .ping()
            .map_or_else(|_| "of an unknown version".into(), |p| p.version);
        format!("poimen-server {version} has no `limits.get`: update the server")
    })?;
    serde_json::from_value(value).map_err(|e| format!("limits.get could not be read: {e}"))
}

/// `(agent, account)`: the default login of Claude, the accounts of the config, and any other the
/// server has readings of. As in the server, a configured account `default` of an agent with a
/// limit source is ignored: that name is the default login.
fn known(home: Option<&Path>, snapshot: &LimitsSnapshot) -> Vec<(String, String)> {
    let root = home
        .and_then(|h| std::fs::read_to_string(settings::config_path(h)).ok())
        .and_then(|text| poimen_core::jsonc::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let mut out = vec![(CLAUDE_AGENT.to_owned(), DEFAULT_ACCOUNT.to_owned())];
    let configured = accounts::from_root(&root, &mut Vec::new())
        .into_iter()
        .filter(|a| {
            a.name != DEFAULT_ACCOUNT || ![CLAUDE_AGENT, COPILOT_AGENT].contains(&a.agent.as_str())
        })
        .map(|a| (a.agent, a.name));
    let read = snapshot
        .accounts
        .iter()
        .map(|a| (a.agent.clone(), a.account.clone()));
    for account in configured.chain(read) {
        if !out.contains(&account) {
            out.push(account);
        }
    }
    out
}

fn entry(
    agent: &str,
    name: &str,
    found: Option<&AccountLimits>,
    thresholds: &Thresholds,
    now_ms: u64,
) -> Value {
    let windows: Vec<Value> =
        found.map_or_else(Vec::new, |a| a.readings.iter().map(window).collect());
    let mut v = json!({"agent": agent, "account": name, "windows": windows});
    // The windows at a start threshold, as `limit_gate::hold` picks one of them.
    match limit_gate::hold(found, thresholds, now_ms) {
        Ok(None) => v["gated"] = json!(false),
        Ok(Some(gate)) => {
            v["gated"] = json!(true);
            v["gate"] = json!({"window": gate.window, "resetsAt": gate.resets_at});
        }
        Err(why) => {
            v["gated"] = json!("unknown");
            v["error"] = json!(why);
        }
    }
    v
}

fn window(r: &LimitReading) -> Value {
    json!({
        "window": r.window,
        "utilization": r.utilization,
        "resetsAt": r.resets_at,
        "readAt": r.read_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_796_544_000_000;
    const RESET: &str = "2026-12-06T09:50:00Z";

    fn account(window: &str, share: f64) -> AccountLimits {
        AccountLimits {
            agent: CLAUDE_AGENT.into(),
            account: DEFAULT_ACCOUNT.into(),
            readings: vec![LimitReading {
                agent: CLAUDE_AGENT.into(),
                account: DEFAULT_ACCOUNT.into(),
                window: window.into(),
                utilization: Some(share),
                resets_at: Some(RESET.into()),
                read_at: NOW,
            }],
            error: None,
        }
    }

    fn judged(a: &AccountLimits, now_ms: u64) -> Value {
        entry(
            CLAUDE_AGENT,
            DEFAULT_ACCOUNT,
            Some(a),
            &Thresholds::default(),
            now_ms,
        )
    }

    #[test]
    fn an_account_is_gated_from_the_start_threshold_of_a_window_on() {
        for (window, below, at) in [("five_hour", 0.799, 0.80), ("seven_day", 0.849, 0.85)] {
            let open = judged(&account(window, below), NOW);
            assert_eq!(open["gated"], false, "{open}");
            assert_eq!(open.get("gate"), None);
            assert_eq!(open.get("error"), None);
            let gated = judged(&account(window, at), NOW);
            assert_eq!(gated["gated"], true, "{gated}");
            assert_eq!(gated["gate"], json!({"window": window, "resetsAt": RESET}));
            assert_eq!(
                gated["windows"],
                json!([{"window": window, "utilization": at, "resetsAt": RESET, "readAt": NOW}])
            );
        }
    }

    #[test]
    fn an_old_reading_is_unknown_and_a_reset_window_is_open() {
        let a = account("five_hour", 0.99);
        let old = judged(&a, NOW + limit_gate::MAX_AGE_MS + 1);
        assert_eq!(old["gated"], "unknown");
        assert_eq!(old["error"], "the limit reading is older than 30 minutes");
        assert_eq!(old["windows"].as_array().map(Vec::len), Some(1));

        // 09:50:00Z, read 5 minutes before.
        let reset = NOW + 110 * 60_000;
        let mut a = a;
        a.readings[0].read_at = reset - 5 * 60_000;
        assert_eq!(judged(&a, reset - 1)["gated"], true);
        assert_eq!(judged(&a, reset)["gated"], false);
    }

    #[test]
    fn the_readings_of_claude_say_nothing_about_another_agent() {
        let snapshot = LimitsSnapshot {
            accounts: vec![account("five_hour", 0.99)],
        };
        assert!(snapshot.find(COPILOT_AGENT, DEFAULT_ACCOUNT).is_none());
        let listed = known(None, &snapshot);
        assert_eq!(listed, [(CLAUDE_AGENT.into(), DEFAULT_ACCOUNT.into())]);
    }
}
