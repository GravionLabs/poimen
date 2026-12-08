//! The start gate of `start_agent` (ADR 0033, #1510) and `prompt_agent` (#1804): at the threshold
//! of the account's limit the call is refused before anything is asked, created or typed.

use poimen_client::protocol::{ErrorCode, LimitsSnapshot};
use poimen_client::{Client, ClientError};
use poimen_core::limit_gate::{self, StartGate};
use serde_json::json;

use super::{Env, Fail};

/// Refuses new work for `argv` (the program or agent kind first) when its account, `account`
/// (`None`: the default one) or opencode's provider, is at its start threshold; see
/// [`limit_gate::start_account`] for what is gated. Without
/// a reading the call is allowed, with a line on stderr; an older server has no gate.
pub(super) fn check(
    client: &Client,
    env: &Env,
    argv: &[String],
    account: Option<&str>,
) -> Result<(), Fail> {
    let Some((agent, account)) = limit_gate::start_account(argv, account) else {
        return Ok(());
    };
    let allowed = |why: &str| {
        crate::note!("poimen: start gate: {why}; allowed");
        Ok(())
    };
    let snapshot: LimitsSnapshot = match client.request("limits.get", json!({})) {
        Ok(value) => match serde_json::from_value(value) {
            Ok(snapshot) => snapshot,
            Err(e) => return allowed(&format!("limits.get could not be read: {e}")),
        },
        Err(ClientError::Server {
            code: ErrorCode::UnknownMethod,
            ..
        }) => return Ok(()),
        Err(e) => return allowed(&format!("limits.get failed: {e}")),
    };
    let account = snapshot.find(agent, &account);
    let thresholds = limit_gate::thresholds_in(env.home.as_deref());
    match limit_gate::start_gate_now(account, &thresholds) {
        StartGate::Open => Ok(()),
        StartGate::Unknown(why) => allowed(&why),
        StartGate::Refused(reason) => Err(Fail::Tool(format!(
            "refused: the account is at its limit for new agents: {reason}"
        ))),
    }
}
