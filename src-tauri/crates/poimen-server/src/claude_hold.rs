//! The pause hook of Claude Code (ADR 0033, #1511): `poimen-server hook claude-hold`, a hook entry
//! of its own next to the status hooks while `limits.pause.enabled` is on. Claude Code waits for
//! its hooks before a tool call and before a prompt; this one returns only once the agent's account
//! is below its pause threshold. It never prints and never decides: the call then proceeds.
//!
//! It fails open: no valid reading, no server or a server that does not answer returns at once, as
//! a line in the hook log.

use std::io::Read;
use std::time::Duration;

use poimen_client::Client;
use poimen_protocol::{LimitsHold, LimitsHoldAnswer};

use crate::hook::{HOOK_BUDGET, HookEnv, Outcome, log_failure, terminal_of};

/// The argument after `hook` on the command line.
pub const NAME: &str = "claude-hold";
/// How often a holding hook asks the server again.
pub const POLL: Duration = Duration::from_secs(30);

/// Runs the hook: returns when the agent may proceed. `config_dir` is `CLAUDE_CONFIG_DIR`; `poll`
/// is [`POLL`], shorter in tests.
pub fn run(
    mut stdin: impl Read + Send + 'static,
    env: &HookEnv,
    config_dir: Option<String>,
    poll: Duration,
) -> Outcome {
    // The payload says nothing the hold needs; it is taken so that Claude Code can write it.
    std::thread::spawn(move || std::io::copy(&mut stdin, &mut std::io::sink()));
    let outcome = hold(env, config_dir, poll);
    log_failure(&outcome, env, "hook claude-hold");
    outcome
}

fn hold(env: &HookEnv, config_dir: Option<String>, poll: Duration) -> Outcome {
    let terminal_id = match terminal_of(env) {
        Ok(id) => id,
        Err(outcome) => return outcome,
    };
    let client = Client::new(&env.socket);
    let request = LimitsHold {
        terminal_id,
        config_dir: config_dir.filter(|d| !d.is_empty()),
    };
    let parent = parent_id();
    loop {
        match client.limits_hold(&request, HOOK_BUDGET) {
            Ok(LimitsHoldAnswer::Hold(_)) => std::thread::sleep(poll),
            Ok(LimitsHoldAnswer::Go { reason: None }) => return Outcome::Ignored,
            Ok(LimitsHoldAnswer::Go { reason: Some(why) }) => {
                return Outcome::Failed(format!("not held: {why}"));
            }
            Err(e) => return Outcome::Failed(format!("not held: {e}")),
        }
        // Claude Code ended without ending its hook: nobody waits, and asking on would keep the
        // pause mark of the terminal.
        if parent_id() != parent {
            return Outcome::Ignored;
        }
    }
}

#[cfg(unix)]
fn parent_id() -> u32 {
    std::os::unix::process::parent_id()
}

#[cfg(not(unix))]
fn parent_id() -> u32 {
    0
}

#[cfg(test)]
#[path = "claude_hold_tests.rs"]
mod tests;
