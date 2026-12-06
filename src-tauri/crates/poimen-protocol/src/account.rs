//! `terminal.set_account` (ADR 0031, #1351): the account an agent of a terminal starts with.
//! Additive: an older server answers `unknown_method`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Params of `terminal.set_account`: the client is about to start the harness `agent` in the
/// terminal with the account `account` of the server's user settings (`accounts`), or with none.
/// The server keeps the name on the terminal (`Terminal.account`) and answers the environment the
/// start has to set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSetAccount {
    pub terminal_id: String,
    /// The harness id (`claude`).
    pub agent: String,
    /// The account name; absent clears the account (the default directory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// The answer of `terminal.set_account`: the variables the start sets for the agent only (the
/// harness's `accountEnv` with the account's directory); empty without an account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountEnv {
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_the_request_and_its_answer() {
        let p: TerminalSetAccount = serde_json::from_value(
            json!({"terminal_id": "t1", "agent": "claude", "account": "work"}),
        )
        .unwrap();
        assert_eq!(p.account.as_deref(), Some("work"));
        let none: TerminalSetAccount =
            serde_json::from_value(json!({"terminal_id": "t1", "agent": "claude"})).unwrap();
        assert_eq!(none.account, None);
        assert_eq!(
            serde_json::to_value(&none).unwrap(),
            json!({"terminal_id": "t1", "agent": "claude"})
        );
        let env: AccountEnv =
            serde_json::from_value(json!({"env": {"CLAUDE_CONFIG_DIR": "/c"}})).unwrap();
        assert_eq!(env.env["CLAUDE_CONFIG_DIR"], "/c");
        assert_eq!(
            serde_json::from_value::<AccountEnv>(json!({})).unwrap(),
            AccountEnv::default()
        );
    }

    #[test]
    fn a_terminal_without_an_account_omits_it_and_an_old_one_parses() {
        let t: crate::Terminal = serde_json::from_value(json!({
            "id": "t1", "space_id": "s1", "name": "n", "cwd": "/", "cols": 80, "rows": 24,
            "status": "running", "account": "work"
        }))
        .unwrap();
        assert_eq!(t.account.as_deref(), Some("work"));
        let mut old = serde_json::to_value(&t).unwrap();
        old.as_object_mut().unwrap().remove("account");
        let t: crate::Terminal = serde_json::from_value(old).unwrap();
        assert_eq!(t.account, None);
        assert!(serde_json::to_value(&t).unwrap().get("account").is_none());
    }
}
