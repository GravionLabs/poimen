//! A system clock that was ahead and went back (#2667): the sweep sets the time up to which due
//! times were handled back to now, for command schedules, script runs and the schedules of
//! machines, also when the correction happened while the server was down.

use super::*;

const EVERY_10: &str = "*/10 * * * *";
/// The script of `EVERY_10`.
const SCRIPT_10: &str = "---\nformat: 1\ntools: [Read, Edit]\n\
                         triggers:\n  - schedule: \"*/10 * * * *\"\n    timezone: UTC\n---\n\
                         Tidy the notes in {dir}.\n";
/// T + 1 h: the corrected clock, a minute before a due time.
const BACK: u64 = BEFORE + HOUR;
/// The next due time after `BACK`.
const NEXT: u64 = BACK + MINUTE;
/// The last due time the wrong clock, a day ahead, saw.
const AHEAD_DUE: u64 = BEFORE + DAY - 9 * MINUTE;

impl Dirs {
    /// The lines of `server.log` about a clock that went back.
    fn clock_lines(&self) -> usize {
        let log = std::fs::read_to_string(self.root.join("state/server.log")).unwrap_or_default();
        log.lines()
            .filter(|l| l.contains("the clock went back"))
            .count()
    }

    fn handled_ms(&self, list: &str) -> u64 {
        let text = std::fs::read_to_string(self.root.join("state/server.json")).unwrap();
        let state: Value = serde_json::from_str(&text).unwrap();
        state[list][0]["handled_ms"].as_u64().unwrap()
    }
}

/// The server after the clock was corrected to `BACK`, restarted when `down`.
fn corrected<'a>(d: &'a Dirs, env: Env<'a>, down: bool) -> Env<'a> {
    let env = if down {
        drop(env);
        d.at(BACK);
        d.start()
    } else {
        env
    };
    env.tick(BACK);
    env
}

/// After the correction of a schedule that ran once while the clock was ahead: nothing is caught
/// up, the next due time is listed, saved as such and starts.
fn runs_again_at_the_next_due_time(d: &Dirs, env: &Env<'_>, list: &str) {
    let info = env.only();
    assert_eq!(info.next_ms, Some(NEXT));
    assert_eq!(info.runs.len(), 1, "nothing is caught up");
    assert_eq!(info.last.unwrap().outcome, ScheduleOutcome::Ok);
    assert_eq!(d.handled_ms(list), BACK);
    env.tick(BACK);
    assert_eq!(d.clock_lines(), 1);

    env.tick(NEXT);
    assert_eq!(env.finished(2).runs[1].due_ms, NEXT);
    assert_eq!(d.clock_lines(), 1);
}

#[test]
fn a_command_schedule_runs_again_after_the_clock_was_ahead() {
    for down in [false, true] {
        let d = Dirs::new();
        d.config(json!([d.schedule(EVERY_10)]), json!({}));
        let env = d.start();
        env.tick(BEFORE);
        env.tick(BEFORE + DAY);
        assert_eq!(env.finished(1).runs[0].due_ms, AHEAD_DUE);

        let env = corrected(&d, env, down);
        runs_again_at_the_next_due_time(&d, &env, "schedules");
        assert_eq!(d.runs_log().len(), 2);
    }
}

#[test]
fn a_script_schedule_runs_again_after_the_clock_was_ahead() {
    for down in [false, true] {
        let d = Dirs::new();
        let path = d.tidy(SCRIPT_10, json!({}));
        let env = d.start();
        env.tick(BEFORE);
        env.register(&path, SCRIPT_10).unwrap();
        env.tick(BEFORE + DAY);
        assert_eq!(env.finished(1).runs[0].due_ms, AHEAD_DUE);

        let env = corrected(&d, env, down);
        runs_again_at_the_next_due_time(&d, &env, "script_schedules");
        assert_eq!(d.runner_log().len(), 2);
    }
}

#[test]
fn a_schedule_of_a_machine_is_due_again_after_the_clock_was_ahead() {
    for down in [false, true] {
        let d = Dirs::new();
        d.trusting_remote(true, json!({}));
        let env = d.start();
        env.tick(BEFORE);
        env.register_remote(EVERY_10).unwrap();
        let app = env.app();
        env.tick(BEFORE + DAY);
        assert_eq!(app.due_ms(), AHEAD_DUE);
        let claim = app.claim(AHEAD_DUE).claim.unwrap();
        app.started(&claim, "t1").unwrap();
        app.ended(&claim, Some(0)).unwrap();

        let env = corrected(&d, env, down);
        let app = env.app();
        let info = env.only();
        assert_eq!((info.next_ms, info.pending_ms), (Some(NEXT), None));
        assert_eq!(info.runs.len(), 1);
        assert_eq!(d.handled_ms("script_schedules"), BACK);
        env.tick(BACK);
        app.no_due();
        env.tick(NEXT);
        assert_eq!(app.due_ms(), NEXT);
        assert!(app.claim(NEXT).claimed);
        assert_eq!(d.clock_lines(), 1);
    }
}

#[test]
fn a_due_time_pending_from_the_wrong_clock_is_dropped() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let env = d.start();
    env.tick(BEFORE);
    env.register_remote(EVERY_10).unwrap();
    env.tick(BEFORE + DAY);
    assert_eq!(env.only().pending_ms, Some(AHEAD_DUE));

    env.tick(BACK);
    assert_eq!(env.only().pending_ms, None);
    let app = env.app();
    env.tick(BACK);
    app.no_due();
    assert!(!app.claim(AHEAD_DUE).claimed);
}

#[test]
fn a_claim_from_the_wrong_clock_is_given_up_12_hours_after_the_correction() {
    let d = Dirs::new();
    d.trusting_remote(true, json!({}));
    let env = d.start();
    env.tick(BEFORE);
    env.register_remote(EVERY_10).unwrap();
    env.tick(BEFORE + DAY);
    // The app that claims is never heard of again.
    assert!(env.app().claim(AHEAD_DUE).claimed);

    env.tick(BACK);
    env.tick(BACK + 12 * HOUR);
    assert_eq!(env.only().pending_ms, Some(BACK + 12 * HOUR - 9 * MINUTE));
}

#[test]
fn a_clock_that_went_back_by_5_minutes_or_less_starts_nothing_twice() {
    let d = Dirs::new();
    d.config(json!([d.schedule(EVERY_10)]), json!({}));
    let env = d.start();
    env.tick(BEFORE);
    let nine = BEFORE + MINUTE;
    env.tick(nine);
    env.finished(1);

    env.tick(nine - 5 * MINUTE);
    assert_eq!(d.handled_ms("schedules"), nine);
    assert_eq!(env.only().next_ms, Some(nine + 10 * MINUTE));
    env.tick(nine);
    assert_eq!(env.only().runs.len(), 1);
    assert_eq!(d.clock_lines(), 0);

    env.tick(nine - 5 * MINUTE - 1);
    assert_eq!(d.handled_ms("schedules"), nine - 5 * MINUTE - 1);
    assert_eq!(env.only().next_ms, Some(nine));
    assert_eq!(d.clock_lines(), 1);
}
