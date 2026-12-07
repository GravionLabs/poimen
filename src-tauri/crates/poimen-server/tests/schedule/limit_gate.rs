//! The start gate of scheduled runs (ADR 0033, #1510) with a stubbed limit source: no network.

use std::sync::Mutex;

use poimen_core::usage::{Login, Window};
use poimen_server::limits::LimitSource;

use super::scripts::SCRIPT;
use super::*;

/// The 5-hour use every account answers, in percent; without one the request fails.
#[derive(Default)]
pub(super) struct Usage(Mutex<Option<f64>>);

impl LimitSource for Usage {
    fn read(&self, _agent: &str, _login: &Login, _home: &Path) -> Result<Vec<Window>, String> {
        let used = self.0.lock().unwrap().ok_or("no Claude Code login found")?;
        Ok(vec![Window {
            label: "5h".into(),
            used_percent: Some(used),
            resets_at: Some("2099-06-15T12:00:00Z".into()),
        }])
    }
}

impl Env<'_> {
    /// Sets the 5-hour use and has the server read it, whatever it read last.
    pub(super) fn used(&self, percent: Option<f64>) {
        *self.dirs.usage.0.lock().unwrap() = percent;
        (self.read_limits)(Instant::now() + Duration::from_secs(3600));
    }

    /// Waits for the last result after a skip; its reason.
    fn gated(&self) -> String {
        let info = self.until(|i| {
            i.last
                .as_ref()
                .is_some_and(|l| l.outcome == ScheduleOutcome::Skipped)
        });
        info.last.unwrap().reason.unwrap()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dirs.root.join("state/server.log")).unwrap_or_default()
    }
}

const REASON: &str =
    "the account is at its limit for new agents: Claude 5h at 80 %, resets 2099-06-1";

/// A repository with the trusted script `text`, due at nine.
fn due_script(d: &Dirs, text: &str) -> String {
    d.git();
    let path = d.script("tidy.md", text);
    d.trusting(&[(&path, text)], json!({}));
    path
}

#[test]
fn a_script_run_at_the_threshold_is_skipped_and_the_next_due_time_tries_again() {
    let d = Dirs::new();
    let path = due_script(&d, SCRIPT);
    let env = d.start();
    env.tick(BEFORE);
    env.register(&path, SCRIPT).unwrap();

    env.used(Some(80.0));
    env.tick(NINE);
    let reason = env.gated();
    assert!(reason.starts_with(REASON), "{reason}");
    assert!(env.log().contains(&format!("did not run: {reason}")));
    assert!(env.only().runs.is_empty());
    assert!(env.spaces().spaces.is_empty(), "no space and no terminal");
    assert_eq!(env.alerts().len(), 1);

    env.used(Some(79.0));
    env.tick(NINE + DAY);
    assert_eq!(env.finished(1).runs[0].due_ms, NINE + DAY);
}

#[test]
fn a_script_run_without_a_valid_reading_starts_and_is_logged() {
    let d = Dirs::new();
    let path = due_script(&d, SCRIPT);
    let env = d.start();
    env.tick(BEFORE);
    env.register(&path, SCRIPT).unwrap();

    // The last reading is over the threshold, but the newest request failed.
    env.used(Some(99.0));
    env.used(None);
    env.tick(NINE);
    env.finished(1);
    let allowed = "start gate: the last limit reading failed: no Claude Code login found; \
                   script .agents/scripts/tidy.md in";
    assert!(env.log().contains(allowed), "{}", env.log());
}

#[test]
fn a_scheduled_command_is_gated_only_when_it_is_claude() {
    let d = Dirs::new();
    let claude = d.root.join("claude");
    std::fs::copy(d.root.join("runner"), &claude).unwrap();
    d.config(
        json!([d.schedule("0 9 * * *")]),
        json!({"tasks": {"modes": [
            {"name": "job", "command": [claude.display().to_string()], "worktree": false}
        ]}}),
    );
    let env = d.start();
    env.tick(BEFORE);
    env.used(Some(80.0));
    env.tick(NINE);
    let reason = env.gated();
    assert!(reason.starts_with(REASON), "{reason}");
    assert!(env.log().contains(&format!("did not run: {reason}")));
    assert!(env.spaces().spaces.is_empty());

    // The same schedule with a command of another program runs.
    d.config(json!([d.schedule("0 9 * * *")]), json!({}));
    env.tick(NINE + DAY);
    env.finished(1);
}

#[test]
fn a_scheduled_opencode_command_is_gated_by_the_budget_of_its_provider() {
    let d = Dirs::new();
    let opencode = d.root.join("opencode");
    std::fs::copy(d.root.join("runner"), &opencode).unwrap();
    let command = [
        &opencode.display().to_string(),
        "--model",
        "anthropic/claude",
    ];
    let budgets = json!([{"provider": "anthropic", "amount": 10, "period": "month"}]);
    d.config(
        json!([d.schedule("0 9 * * *")]),
        json!({"limits": {"budgets": budgets}, "tasks": {"modes": [
            {"name": "job", "command": command, "worktree": false}
        ]}}),
    );
    let env = d.start();
    env.tick(BEFORE);
    let spend = json!({"message_id": "m1", "provider": "anthropic", "cost": 9,
                       "completed_at": BEFORE});
    env.client.request("limits.spend", spend).unwrap();
    env.tick(NINE);
    let reason = env.gated();
    let why = "opencode anthropic month budget at 90 %, resets ";
    assert!(reason.contains(why), "{reason}");
    assert!(env.spaces().spaces.is_empty());
}
