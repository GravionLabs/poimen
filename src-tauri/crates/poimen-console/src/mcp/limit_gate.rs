//! The start gate of `start_agent` (ADR 0033, #1510): at the threshold of the account's limit the
//! start is refused before anything is asked or created.

use poimen_client::protocol::{DEFAULT_ACCOUNT, ErrorCode, LimitsSnapshot};
use poimen_client::{Client, ClientError};
use poimen_core::limit_gate::{self, StartGate};
use serde_json::json;

use super::{Env, Fail};

/// Refuses a start of `program` whose account is at its threshold. A start sets no account, so
/// Claude runs on the default one; another program is never gated. Without a reading the start is
/// allowed, with a line on stderr; an older server has no gate.
pub(super) fn check(client: &Client, env: &Env, program: &str) -> Result<(), Fail> {
    if !limit_gate::is_claude(program) {
        return Ok(());
    }
    let allowed = |why: &str| {
        crate::note!("poimen: start gate: {why}; the start is allowed");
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
    let account = snapshot
        .accounts
        .iter()
        .find(|a| a.account == DEFAULT_ACCOUNT);
    let thresholds = limit_gate::thresholds_in(env.home.as_deref());
    match limit_gate::start_gate_now(account, &thresholds) {
        StartGate::Open => Ok(()),
        StartGate::Unknown(why) => allowed(&why),
        StartGate::Refused(reason) => Err(Fail::Tool(format!(
            "refused: the account is at its limit for new agents: {reason}"
        ))),
    }
}
