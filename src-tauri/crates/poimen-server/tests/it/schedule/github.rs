//! The GitHub triggers of bots (#1843, ADR 0036) with a fake `gh`: no test calls the network.

use std::io;
use std::path::Path;
use std::sync::Mutex;

use poimen_core::github::{Output, Runner};
use poimen_core::trust::sha256_hex;

use super::*;

/// A bot with both triggers and no schedule.
const BOT: &str = "---\nformat: 1\ntools: [Read, Edit]\ntriggers:\n  \
                   - github: o/r\n    event: ci_failed\n  \
                   - github: o/r\n    event: issue_labeled\n    label: bot\n---\n\
                   Read the inbox.\n";
/// Only the failed runs.
const CI_BOT: &str = "---\nformat: 1\ntools: [Read, Edit]\ntriggers:\n  \
                      - github: o/r\n    event: ci_failed\n---\nRead the inbox.\n";
const POLL: u64 = 5 * MINUTE;

/// How `gh` fails.
#[derive(Clone, Copy)]
pub(super) enum Failure {
    Missing,
    Stderr(&'static str),
    /// The answer of `--include` and what `gh` says to it.
    Response(&'static str, &'static str),
}

type Hook = Box<dyn FnOnce() + Send>;

/// The repository `o/r` as `gh` shows it: newest first.
#[derive(Default)]
pub(super) struct FakeGh {
    runs: Mutex<Vec<Value>>,
    events: Mutex<Vec<Value>>,
    /// The new issues and pull requests, and the comments (`events.rs`).
    pub(super) issues: Mutex<Vec<Value>>,
    pub(super) comments: Mutex<Vec<Value>>,
    failure: Mutex<Option<Failure>>,
    /// The pull requests by path (`pr_watch.rs`).
    pub(super) pulls: Mutex<std::collections::HashMap<String, Value>>,
    /// Calls of a path with this part fail.
    broken: Mutex<Option<&'static str>>,
    calls: Mutex<Vec<String>>,
    /// Runs once, in the middle of the next call.
    hook: Mutex<Option<Hook>>,
}

impl FakeGh {
    pub(super) fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// The calls after the first `skip`, each with an `If-None-Match`.
    pub(super) fn conditional_since(&self, skip: usize) -> Vec<String> {
        let calls = self.calls().split_off(skip);
        for call in &calls {
            assert!(call.contains("-H If-None-Match: "), "unconditional: {call}");
        }
        calls
    }

    fn run(&self, run: Value) {
        self.runs.lock().unwrap().insert(0, run);
    }

    pub(super) fn event(&self, event: Value) {
        self.events.lock().unwrap().insert(0, event);
    }

    pub(super) fn fail(&self, failure: Option<Failure>) {
        *self.failure.lock().unwrap() = failure;
    }

    pub(super) fn break_path(&self, part: Option<&'static str>) {
        *self.broken.lock().unwrap() = part;
    }

    pub(super) fn during_next_call(&self, hook: impl FnOnce() + Send + 'static) {
        *self.hook.lock().unwrap() = Some(Box::new(hook));
    }
}

pub(super) struct Gh(pub(super) Arc<FakeGh>);

impl Runner for Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.0.calls.lock().unwrap().push(args.join(" "));
        let hook = self.0.hook.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
        let output = |code, stdout: String, stderr: &str| Output {
            code: Some(code),
            stdout,
            stderr: stderr.to_owned(),
        };
        match *self.0.failure.lock().unwrap() {
            Some(Failure::Missing) => return Err(io::ErrorKind::NotFound.into()),
            Some(Failure::Stderr(text)) => return Ok(output(1, String::new(), text)),
            Some(Failure::Response(answer, text)) => {
                return Ok(output(1, answer.to_owned(), text));
            }
            None => {}
        }
        let broken = *self.0.broken.lock().unwrap();
        if broken.is_some_and(|part| args.iter().any(|a| a.contains(part))) {
            return Ok(output(1, String::new(), "gh: Server Error (HTTP 500)"));
        }
        let runs = "repos/o/r/actions/runs?status=failure&exclude_pull_requests=true&per_page=100";
        let events = "repos/o/r/issues/events?per_page=100&page=";
        let (sent, path) = match args {
            [api, include, path] if api == "api" && include == "--include" => (None, path),
            [api, include, flag, header, path]
                if api == "api" && include == "--include" && flag == "-H" =>
            {
                (header.strip_prefix("If-None-Match: "), path)
            }
            other => panic!("an unexpected call of gh: {other:?}"),
        };
        let body = match path {
            path if path == runs => {
                let runs = self.0.runs.lock().unwrap();
                json!({"workflow_runs": runs.iter().take(100).collect::<Vec<_>>()})
            }
            path if path.starts_with(events) => {
                let page: usize = path[events.len()..].parse().unwrap();
                let events = self.0.events.lock().unwrap();
                json!(
                    events
                        .iter()
                        .skip((page - 1) * 100)
                        .take(100)
                        .collect::<Vec<_>>()
                )
            }
            path => match self.0.other(path) {
                Some(body) => body,
                None => panic!("an unexpected path of gh: {path}"),
            },
        };
        let body = body.to_string();
        let etag = format!("W/\"{}\"", sha256_hex(&body));
        if sent == Some(etag.as_str()) {
            let answer = format!("HTTP/2.0 304 Not Modified\r\nEtag: {etag}\r\n\r\n");
            return Ok(output(1, answer, "gh: HTTP 304"));
        }
        let answer = format!("HTTP/2.0 200 OK\r\nEtag: {etag}\r\n\r\n{body}");
        Ok(output(0, answer, ""))
    }

    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

/// A run of `o/r` that failed on its branch `main`.
fn failed(id: u64) -> Value {
    json!({
        "id": id, "display_title": format!("Fix {id}"), "head_branch": "main",
        "status": "completed", "conclusion": "failure",
        "html_url": format!("https://github.com/o/r/actions/runs/{id}"),
        "updated_at": "2026-01-10T09:00:00Z",
        "repository": {"id": 1}, "head_repository": {"id": 1},
        "head_commit": {"message": "a long text"},
    })
}

/// The label `label` was added to an issue.
fn labeled(id: u64, label: &str) -> Value {
    json!({
        "id": id, "event": "labeled", "label": {"name": label},
        "created_at": "2026-01-10T09:00:00Z",
        "issue": {"number": 7, "title": "It breaks", "body": "a long text",
                  "html_url": "https://github.com/o/r/issues/7"},
    })
}

impl Dirs {
    /// The bot home with the consented script `text`; `triggers` goes to the user config.
    fn bot(&self, text: &str, triggers: Value) -> String {
        self.git();
        std::fs::write(self.root.join("repo/SOUL.md"), "A bot.\n").unwrap();
        let path = self.script("bot.md", text);
        self.trusting(&[(&path, text)], triggers);
        path
    }

    /// The names in `inbox/`, sorted.
    fn inbox(&self) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(self.root.join("repo/inbox")) else {
            return Vec::new();
        };
        let mut names: Vec<_> = dir
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn inbox_file(&self, name: &str) -> Value {
        let text = std::fs::read_to_string(self.root.join("repo/inbox").join(name)).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

impl Env<'_> {
    /// Sets the clock and waits for the end of the poll that is then due.
    pub(super) fn poll(&self, ms: u64) {
        self.tick(ms);
        let deadline = Instant::now() + LONG;
        while (self.polling)() {
            assert!(Instant::now() < deadline, "the poll does not end");
            let _ = self.events.recv_timeout(Duration::from_millis(20));
        }
    }

    /// The first row of the bot: it has the runs.
    pub(super) fn bot(&self) -> ScheduleInfo {
        self.list().schedules.remove(0)
    }

    /// Waits for the end of the bot's run number `n` (from 1).
    pub(super) fn bot_ran(&self, n: usize) -> ScheduleInfo {
        let deadline = Instant::now() + LONG;
        loop {
            let info = self.bot();
            if info.runs.len() == n && info.runs[n - 1].outcome != ScheduleOutcome::Running {
                return info;
            }
            assert!(Instant::now() < deadline, "the bot stays {info:?}");
            let _ = self.events.recv_timeout(Duration::from_millis(50));
        }
    }

    fn bot_skipped(&self) -> Option<String> {
        let last = self.bot().last.expect("a last result");
        assert_eq!(last.outcome, ScheduleOutcome::Skipped);
        last.reason
    }
}

/// A server with the bot of `text` whose first poll was at `NINE`.
fn polled<'a>(d: &'a Dirs, path: &str, text: &str) -> Env<'a> {
    d.at(NINE);
    let env = d.start();
    env.register(path, text).unwrap();
    env.poll(NINE);
    assert!(!d.gh.calls().is_empty(), "the first poll");
    env
}

#[test]
fn the_events_of_one_poll_are_files_and_start_one_run_and_the_first_poll_starts_none() {
    let d = Dirs::new();
    let path = d.bot(BOT, json!({}));
    d.gh.run(failed(10));
    d.gh.event(labeled(20, "bot"));
    let env = polled(&d, &path, BOT);
    assert!(d.inbox().is_empty() && env.bot().runs.is_empty());
    assert_eq!(d.gh.calls().len(), 2);

    d.gh.run(failed(12));
    d.gh.event(labeled(21, "Bot"));
    // Not yet 5 minutes later.
    env.poll(NINE + POLL - 1);
    assert_eq!(d.gh.calls().len(), 2);
    env.poll(NINE + POLL);
    let info = env.bot_ran(1);
    assert_eq!(info.runs[0].due_ms, NINE + POLL);
    assert_eq!(
        d.runner_log(),
        [format!(
            "run {}/{path} --expect-sha256={} --triggered --dir={}",
            d.repo(),
            sha256_hex(BOT),
            d.repo()
        )]
    );
    assert_eq!(d.inbox(), ["ci_failed-12.json", "issue_labeled-21.json"]);
    assert_eq!(
        d.inbox_file("ci_failed-12.json"),
        json!({"event": "ci_failed", "repo": "o/r", "run": 12, "title": "Fix 12",
               "branch": "main", "url": "https://github.com/o/r/actions/runs/12",
               "at": "2026-01-10T09:00:00Z"})
    );
    assert_eq!(
        d.inbox_file("issue_labeled-21.json"),
        json!({"event": "issue_labeled", "repo": "o/r", "number": 7, "title": "It breaks",
               "label": "Bot", "url": "https://github.com/o/r/issues/7",
               "at": "2026-01-10T09:00:00Z"})
    );

    // A run that was started earlier and failed later is an event of its own.
    d.gh.run(failed(11));
    env.poll(NINE + 2 * POLL);
    env.bot_ran(2);
    assert!(d.inbox().contains(&"ci_failed-11.json".to_owned()));
    env.poll(NINE + 3 * POLL);
    assert_eq!(env.bot().runs.len(), 2);
}

#[test]
fn a_run_of_a_fork_another_event_another_label_and_a_pull_request_start_nothing() {
    let d = Dirs::new();
    let path = d.bot(BOT, json!({}));
    let env = polled(&d, &path, BOT);
    let mut fork = failed(11);
    fork["head_repository"] = json!({"id": 2});
    let mut gone = failed(12);
    gone["head_repository"] = Value::Null;
    let mut cancelled = failed(13);
    cancelled["conclusion"] = json!("cancelled");
    for run in [fork, gone, cancelled] {
        d.gh.run(run);
    }
    let mut unlabeled = labeled(22, "bot");
    unlabeled["event"] = json!("unlabeled");
    let mut pull = labeled(23, "bot");
    pull["issue"]["pull_request"] = json!({"url": "x"});
    for event in [labeled(21, "other"), unlabeled, pull] {
        d.gh.event(event);
    }
    env.poll(NINE + POLL);
    assert_eq!(d.gh.calls().len(), 4);
    assert!(d.inbox().is_empty() && env.bot().last.is_none());
}

#[test]
fn an_event_starts_one_run_also_after_a_restart_and_with_a_clock_that_goes_backwards() {
    let d = Dirs::new();
    let path = d.bot(BOT, json!({}));
    let env = polled(&d, &path, BOT);
    d.gh.run(failed(11));
    d.gh.event(labeled(21, "bot"));
    env.poll(NINE + POLL);
    env.bot_ran(1);
    let stored = &d.state()["script_schedules"][0]["github"];
    assert_eq!(
        stored[0]["position"],
        json!({"known": true, "after": 0, "seen": [11]})
    );
    assert_eq!(stored[1]["position"], json!({"known": true, "after": 21}));

    let calls = d.gh.calls().len();
    env.poll(NINE - DAY);
    assert_eq!(d.gh.calls().len(), calls + 2, "polled at the earlier time");
    // A newest event that was deleted does not move the position back.
    d.gh.events.lock().unwrap().clear();
    env.poll(NINE - DAY + POLL);
    d.gh.event(labeled(21, "bot"));
    env.poll(NINE - DAY + 2 * POLL);
    drop(env);

    d.at(NINE + 2 * POLL);
    let env = d.start();
    env.poll(NINE + 2 * POLL);
    assert_eq!(d.gh.calls().len(), calls + 8);
    assert_eq!(env.bot().runs.len(), 1);
    assert_eq!(d.runner_log().len(), 1);

    // What happened meanwhile is new.
    d.gh.run(failed(12));
    env.poll(NINE + 3 * POLL);
    env.bot_ran(2);
}

#[test]
fn the_position_is_on_disk_before_the_run_starts() {
    let d = Dirs::new();
    let path = d.bot(CI_BOT, json!({}));
    // The server records the run with its terminal id once it has started it. The runner waits
    // for that save and copies the file it replaced (`server.json.bak`): the last one written
    // before the start.
    let runner = format!(
        "#!/bin/sh\nstate='{0}/state/server.json'\nn=0\n\
         until grep -q \"\\\"$POIMEN_TERMINAL_ID\\\"\" \"$state\"; do\n\
         n=$((n+1)); [ $n -lt 20000 ] || exit 1\ndone\n\
         cp \"$state.bak\" '{0}/before-start.json'\n",
        d.root.display()
    );
    std::fs::write(d.root.join("runner"), runner).unwrap();
    let env = polled(&d, &path, CI_BOT);
    let position = |seen: Value| {
        let text = std::fs::read_to_string(d.root.join("before-start.json")).unwrap();
        let state: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            state["script_schedules"][0]["github"][0]["position"]["seen"],
            seen
        );
    };
    // The first run creates the space of the repository, and that saves the position too.
    d.gh.run(failed(11));
    env.poll(NINE + POLL);
    let info = env.bot_ran(1);
    assert_eq!(info.runs[0].outcome, ScheduleOutcome::Ok, "{info:?}");
    position(json!([11]));
    // The second one has its space: only the save of the poll is there before it starts.
    d.gh.run(failed(12));
    env.poll(NINE + 2 * POLL);
    let info = env.bot_ran(2);
    assert_eq!(info.runs[1].outcome, ScheduleOutcome::Ok, "{info:?}");
    position(json!([11, 12]));
}

#[test]
fn a_blocked_event_is_written_and_skipped_and_not_started_later() {
    let switch = json!({"disabledScripts": {"REPO": [".agents/scripts/bot.md"]}});
    for (triggers, reason) in [
        (json!({"paused": true}), "paused"),
        (switch, "switched off"),
        (
            json!({"maxRunsPerDay": 1}),
            "the limit of runs per day is reached",
        ),
    ] {
        let d = Dirs::new();
        let text = triggers.to_string().replace("REPO", &d.repo());
        let path = d.bot(CI_BOT, json!({}));
        let env = polled(&d, &path, CI_BOT);
        d.gh.run(failed(11));
        env.poll(NINE + POLL);
        env.bot_ran(1);

        d.trusting(&[(&path, CI_BOT)], serde_json::from_str(&text).unwrap());
        d.gh.run(failed(12));
        env.poll(NINE + 2 * POLL);
        assert_eq!(env.bot_skipped().as_deref(), Some(reason));
        assert_eq!(d.inbox(), ["ci_failed-11.json", "ci_failed-12.json"]);
        assert_eq!(env.alerts().len(), 1);

        d.trusting(&[(&path, CI_BOT)], json!({}));
        env.poll(NINE + 3 * POLL);
        assert_eq!(env.bot().runs.len(), 1, "{reason}");
        assert_eq!(d.runner_log().len(), 1, "{reason}");
    }
}

#[test]
fn an_event_during_a_run_at_the_limit_of_the_account_or_after_a_change_of_the_script_is_skipped() {
    let d = Dirs::new();
    let path = d.bot(CI_BOT, json!({}));
    let env = polled(&d, &path, CI_BOT);
    d.hold(true);
    d.gh.run(failed(11));
    env.poll(NINE + POLL);
    assert_eq!(env.bot().runs.len(), 1);
    d.gh.run(failed(12));
    env.poll(NINE + 2 * POLL);
    let busy = "the last run is still running";
    assert_eq!(env.bot_skipped().as_deref(), Some(busy));
    d.hold(false);
    env.bot_ran(1);

    env.used(Some(80.0));
    d.gh.run(failed(13));
    env.poll(NINE + 3 * POLL);
    let reason = env.bot_skipped().unwrap();
    assert!(reason.contains("at its limit"), "{reason}");
    env.used(Some(1.0));

    // The consent is for the content before the change.
    d.script("bot.md", &format!("{CI_BOT}More.\n"));
    d.gh.run(failed(14));
    env.poll(NINE + 4 * POLL);
    let changed = "the script changed since it was registered; it waits for trust";
    assert_eq!(env.bot_skipped().as_deref(), Some(changed));

    d.script("bot.md", CI_BOT);
    env.poll(NINE + 5 * POLL);
    assert_eq!(d.inbox().len(), 4);
    assert_eq!(d.runner_log().len(), 1);
}

#[test]
fn a_failing_gh_is_the_reason_gives_one_alert_and_doubles_the_wait() {
    for (failure, reason) in [
        (Failure::Missing, "gh is not installed"),
        (
            Failure::Stderr("To get started with GitHub CLI, please run:  gh auth login"),
            "gh is not logged in to GitHub",
        ),
        (
            Failure::Stderr("error connecting to api.github.com"),
            "GitHub cannot be reached",
        ),
        (
            Failure::Stderr("gh: API rate limit exceeded (HTTP 403)"),
            "the rate limit of GitHub is reached",
        ),
        (
            Failure::Response(
                "HTTP/2.0 403 Forbidden\r\nX-Ratelimit-Remaining: 0\r\n\r\n{}",
                "gh: Forbidden (HTTP 403)",
            ),
            "the rate limit of GitHub is reached",
        ),
    ] {
        let d = Dirs::new();
        let path = d.bot(CI_BOT, json!({}));
        let env = polled(&d, &path, CI_BOT);
        assert_eq!(env.bot().reason, None);
        d.gh.fail(Some(failure));
        d.gh.run(failed(11));
        let mut now = NINE + POLL;
        env.poll(now);
        assert_eq!(env.bot().reason.as_deref(), Some(reason));
        for wait in [10, 20, 40, 60, 60] {
            let calls = d.gh.calls().len();
            env.poll(now + wait * MINUTE - 1);
            assert_eq!(d.gh.calls().len(), calls, "{wait} minutes: {reason}");
            now += wait * MINUTE;
            env.poll(now);
            assert!(d.gh.calls().len() > calls, "{wait} minutes: {reason}");
        }
        let alerts = env.alerts();
        assert_eq!(alerts.len(), 1);
        assert_eq!(
            (alerts[0].count, alerts[0].reason.as_deref()),
            (1, Some(reason))
        );
        assert!(env.bot().runs.is_empty() && d.inbox().is_empty());

        // It works again: the event that waited starts the run, and the wait is 5 minutes.
        d.gh.fail(None);
        now += HOUR;
        env.poll(now);
        assert_eq!(env.bot_ran(1).reason, None);
        let calls = d.gh.calls().len();
        env.poll(now + POLL);
        assert_eq!(d.gh.calls().len(), calls + 1);
    }
}

#[test]
fn without_a_consented_trigger_of_a_bot_gh_is_never_called() {
    let schedule = super::scripts::SCRIPT;
    for (text, soul, consent) in [
        (schedule, true, true),
        (BOT, false, true),
        (BOT, true, false),
    ] {
        let d = Dirs::new();
        let path = d.bot(text, json!({}));
        if !soul {
            std::fs::remove_file(d.root.join("repo/SOUL.md")).unwrap();
        }
        if !consent {
            let manual = json!({d.repo(): {path.clone(): sha256_hex(text)}});
            d.config(json!([]), json!({"trustedScripts": manual}));
        }
        let env = d.start();
        env.register(&path, text).unwrap();
        for i in 0..3 {
            env.poll(NINE - HOUR + i * POLL);
        }
        assert_eq!(d.gh.calls(), [""; 0]);
    }

    // A consent that is taken back ends the polls.
    let d = Dirs::new();
    let path = d.bot(BOT, json!({}));
    let env = polled(&d, &path, BOT);
    d.trusting(&[], json!({}));
    env.poll(NINE + POLL);
    assert_eq!(d.gh.calls().len(), 2);
}

#[test]
fn an_answer_counts_only_while_the_registration_and_the_consent_hold() {
    // Unregistered, or the consent taken back, while `gh` runs.
    for unregister in [true, false] {
        let d = Arc::new(Dirs::new());
        let path = d.bot(CI_BOT, json!({}));
        let env = polled(&d, &path, CI_BOT);
        d.gh.run(failed(11));
        let client = env.client.clone();
        let params = json!({"root": d.repo(), "path": path});
        let config = poimen_core::settings::config_path(&d.root.join("home"));
        d.gh.during_next_call(move || {
            if unregister {
                client.request("schedule.unregister", params).unwrap();
            } else {
                std::fs::write(config, "{}").unwrap();
            }
        });
        env.poll(NINE + POLL);
        assert_eq!(d.gh.calls().len(), 2);
        assert!(d.inbox().is_empty() && d.runner_log().is_empty());
    }
}

#[test]
fn a_new_consent_starts_with_a_first_poll() {
    let d = Dirs::new();
    let path = d.bot(CI_BOT, json!({}));
    let env = polled(&d, &path, CI_BOT);
    let text = format!("{CI_BOT}More.\n");
    d.script("bot.md", &text);
    d.trusting(&[(&path, &text)], json!({}));
    d.gh.run(failed(11));
    env.register(&path, &text).unwrap();
    env.poll(NINE + POLL);
    assert!(d.inbox().is_empty() && env.bot().runs.is_empty());
    d.gh.run(failed(12));
    env.poll(NINE + 2 * POLL);
    env.bot_ran(1);
    assert_eq!(d.inbox(), ["ci_failed-12.json"]);
}

#[test]
fn a_server_that_shuts_down_starts_no_run_of_a_poll() {
    let d = Dirs::new();
    let path = d.bot(CI_BOT, json!({}));
    let env = polled(&d, &path, CI_BOT);
    d.gh.run(failed(11));
    let client = env.client.clone();
    d.gh.during_next_call(move || {
        client.request("server.shutdown", json!({})).unwrap();
        // Answered before it begins; once it has, nothing answers any more.
        let deadline = Instant::now() + LONG;
        while client.request("space.list", json!({})).is_ok() {
            assert!(Instant::now() < deadline, "the server goes on");
            thread::yield_now();
        }
    });
    env.poll(NINE + POLL);
    let calls = d.gh.calls().len();
    env.poll(NINE + 2 * POLL);
    assert_eq!(d.gh.calls().len(), calls, "no poll either");
    assert!(d.runner_log().is_empty() && d.inbox().is_empty());
}

#[test]
fn an_inbox_that_leads_out_of_the_home_is_refused_and_starts_nothing() {
    let d = Dirs::new();
    let path = d.bot(CI_BOT, json!({}));
    let env = polled(&d, &path, CI_BOT);
    let elsewhere = d.root.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, d.root.join("repo/inbox")).unwrap();
    d.gh.run(failed(11));
    env.poll(NINE + POLL);
    let refused = "inbox is not a directory of the bot home";
    assert_eq!(env.bot_skipped().as_deref(), Some(refused));
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);

    // A link that stays inside is one too.
    std::fs::remove_file(d.root.join("repo/inbox")).unwrap();
    std::os::unix::fs::symlink(".agents", d.root.join("repo/inbox")).unwrap();
    d.gh.run(failed(12));
    env.poll(NINE + 2 * POLL);
    assert_eq!(env.alerts()[0].count, 2);
    assert!(d.runner_log().is_empty());
}

#[test]
fn the_inbox_keeps_50_events_and_the_files_of_others() {
    let d = Dirs::new();
    let path = d.bot(BOT, json!({}));
    d.gh.event(labeled(1, "bot"));
    let env = polled(&d, &path, BOT);
    let inbox = d.root.join("repo/inbox");
    std::fs::create_dir(&inbox).unwrap();
    std::fs::write(inbox.join("notes.json"), "{}").unwrap();
    // A link with the name of an event is replaced, not followed.
    std::fs::write(d.root.join("target"), "kept").unwrap();
    std::os::unix::fs::symlink(d.root.join("target"), inbox.join("ci_failed-11.json")).unwrap();
    d.gh.run(failed(11));
    env.poll(NINE + POLL);
    env.bot_ran(1);
    assert_eq!(d.inbox(), ["ci_failed-11.json", "notes.json"]);
    assert_eq!(
        std::fs::read_to_string(d.root.join("target")).unwrap(),
        "kept"
    );

    for id in 100..149 {
        d.gh.event(labeled(id, "bot"));
    }
    env.poll(NINE + 2 * POLL);
    env.bot_ran(2);
    assert_eq!(d.inbox().len(), 51);
    // One more: the oldest goes.
    d.gh.event(labeled(149, "bot"));
    env.poll(NINE + 3 * POLL);
    env.bot_ran(3);
    let names = d.inbox();
    assert_eq!(names.len(), 51);
    assert!(!names.contains(&"ci_failed-11.json".to_owned()));
    assert!(names.contains(&"notes.json".to_owned()));

    // More than a page at once: the newest 50 stay.
    for id in 1000..1150 {
        d.gh.event(labeled(id, "bot"));
    }
    env.poll(NINE + 4 * POLL);
    env.bot_ran(4);
    let names = d.inbox();
    assert_eq!(names.len(), 51);
    assert_eq!(names[0], "issue_labeled-1100.json");
    assert!(d.gh.calls().iter().any(|c| c.ends_with("page=2")));
}

#[test]
fn a_failure_that_enters_a_full_page_is_not_new() {
    let d = Dirs::new();
    let path = d.bot(CI_BOT, json!({}));
    for id in 1..=101 {
        d.gh.run(failed(id));
    }
    let env = polled(&d, &path, CI_BOT);
    // A deleted run lets the oldest failure enter the page.
    d.gh.runs.lock().unwrap().remove(0);
    env.poll(NINE + POLL);
    assert!(d.inbox().is_empty() && env.bot().last.is_none());
}

/// Whether a file below `dir` has `text`.
fn written(dir: &Path, text: &str) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|entry| {
        let path = entry.path();
        match entry.file_type().unwrap() {
            t if t.is_dir() => written(&path, text),
            t if t.is_file() => {
                String::from_utf8_lossy(&std::fs::read(path).unwrap()).contains(text)
            }
            _ => false,
        }
    })
}

#[test]
fn an_unchanged_poll_is_conditional_and_a_change_after_it_is_found() {
    let d = Dirs::new();
    let path = d.bot(BOT, json!({}));
    d.gh.run(failed(10));
    d.gh.event(labeled(20, "bot"));
    let env = polled(&d, &path, BOT);
    assert!(d.gh.calls().iter().all(|c| !c.contains("If-None-Match")));

    env.poll(NINE + POLL);
    assert_eq!(d.gh.conditional_since(2).len(), 2);
    assert!(d.inbox().is_empty() && env.bot().last.is_none());

    d.gh.run(failed(11));
    env.poll(NINE + 2 * POLL);
    env.bot_ran(1);
    d.gh.event(labeled(21, "bot"));
    env.poll(NINE + 3 * POLL);
    env.bot_ran(2);
    assert_eq!(d.inbox(), ["ci_failed-11.json", "issue_labeled-21.json"]);
    // The answers have the bodies of issues and runs: no file has them.
    assert!(!written(&d.root, "a long text"));
}

#[test]
fn an_unchanged_first_page_of_the_events_reads_no_further_page() {
    let d = Dirs::new();
    let path = d.bot(BOT, json!({}));
    for id in 1..=150 {
        d.gh.event(labeled(id, "other"));
    }
    let env = polled(&d, &path, BOT);
    env.poll(NINE + POLL);
    let calls = d.gh.conditional_since(2);
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls.iter().all(|c| !c.ends_with("page=2")), "{calls:?}");
}
