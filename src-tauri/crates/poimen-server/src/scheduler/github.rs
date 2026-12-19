//! The GitHub triggers of bots (#1843, ADR 0036): while the server runs it polls GitHub with the
//! user's `gh` for the triggers of registered, consented bots. New events are written to `inbox/`
//! of the bot home (`inbox.rs`) and start one triggered run with the limits of a schedule; an event
//! that one of them blocks stays in `inbox/` and is recorded as skipped. The position of a trigger
//! is in `server.json` before the run starts and only moves forward, so no event starts two runs.
//! `gh` runs outside the `inner` lock; what it answered counts only when the registration, its
//! hash, the consent and the position are still those the poll began with.

use std::fmt;
use std::sync::Arc;
use std::thread;

use poimen_core::github::{GhError, Output, Runner, SystemRunner};
use poimen_core::github_hosts::GITHUB_COM;
use poimen_core::github_triggers::{self, GithubEvent, GithubTrigger};
use poimen_core::schedules::Schedules;
use poimen_core::script_trust::{TrustedScripts, trusted_scripts};
use poimen_protocol::ScheduleOutcome;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::alerts::{Alerts, Subject};
use super::conditional::Reader;
use super::script_runs::{self, Reading, ScriptDue};
use super::scripts::ScriptRegistration;
use super::{configured, inbox};
use crate::{Server, Shared, lock};

pub(super) const POLL_MS: u64 = 5 * 60 * 1000;
const MAX_WAIT_MS: u64 = 60 * 60 * 1000;
/// What one request asks for, the most GitHub gives.
pub(super) const PAGE: usize = 100;
/// The pages of issue events read in one poll; events beyond them are lost.
pub(super) const MAX_PAGES: usize = 10;
/// The handled runs of a `ci_failed` trigger kept one by one.
const KEEP_SEEN: usize = 3 * PAGE;

/// A GitHub trigger of a bot and its position, as `server.json` keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredGithub {
    repo: String,
    /// The label of `issue_labeled`; a `ci_failed` trigger has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default)]
    position: Position,
    #[serde(skip)]
    poll: Poll,
}

/// What of a trigger is handled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Position {
    /// The first poll was made: later events start runs.
    #[serde(default)]
    known: bool,
    /// Every id up to here is handled.
    #[serde(default)]
    after: u64,
    /// The handled runs above `after`: a run can fail after one with a higher id did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seen: Vec<u64>,
}

/// When a trigger is polled next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Poll {
    next_ms: u64,
    /// 0 before the first poll.
    wait_ms: u64,
    /// Why the last poll failed.
    pub(super) error: Option<String>,
}

impl Poll {
    pub(super) fn due(&self, now: u64) -> bool {
        // Further away than the wait: the clock went backwards.
        now >= self.next_ms || self.next_ms - now > self.wait_ms
    }

    pub(super) fn done(&mut self, now: u64, error: Option<String>) {
        self.wait_ms = match error {
            Some(_) => (self.wait_ms.max(POLL_MS) * 2).min(MAX_WAIT_MS),
            None => POLL_MS,
        };
        self.next_ms = now + self.wait_ms;
        self.error = error;
    }
}

impl StoredGithub {
    fn new(trigger: &GithubTrigger) -> Self {
        Self {
            repo: trigger.repo.clone(),
            label: match &trigger.event {
                GithubEvent::CiFailed => None,
                GithubEvent::IssueLabeled { label } => Some(label.clone()),
            },
            ..Self::default()
        }
    }

    fn is(&self, trigger: &GithubTrigger) -> bool {
        let other = Self::new(trigger);
        self.repo == other.repo && self.label == other.label
    }
}

/// An event of GitHub: its id and the content of its file.
struct Found {
    id: u64,
    name: String,
    content: Value,
}

/// The answer of one poll of a trigger.
struct Answer {
    position: Position,
    /// Oldest first; none at the first poll.
    events: Vec<Found>,
}

/// The `gh` of the poll; tests replace it.
#[derive(Clone)]
pub(crate) struct Gh(Arc<dyn Runner + Send + Sync>);

impl Default for Gh {
    fn default() -> Self {
        Self(Arc::new(SystemRunner))
    }
}

impl Gh {
    pub(super) fn new(runner: impl Runner + Send + Sync + 'static) -> Self {
        Self(Arc::new(runner))
    }
}

impl fmt::Debug for Gh {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Gh")
    }
}

impl Runner for Gh {
    fn gh(&self, args: &[String]) -> std::io::Result<Output> {
        self.0.gh(args)
    }

    fn gh_on(&self, host: &str, args: &[String]) -> std::io::Result<Output> {
        self.0.gh_on(host, args)
    }

    fn now(&self) -> std::time::Duration {
        self.0.now()
    }
}

/// The items of an answer; another shape is an error and not "nothing new".
pub(super) fn items(value: Option<&Value>) -> Result<&[Value], GhError> {
    value
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| GhError::Other {
            message: "the answer has an unknown shape".into(),
        })
}

pub(super) fn id_of(value: &Value) -> Option<u64> {
    value.get("id").and_then(Value::as_u64)
}

fn ask(client: &Reader, trigger: &StoredGithub) -> Result<Answer, GhError> {
    let mut answer = match &trigger.label {
        None => failed_runs(client, trigger)?,
        Some(label) => labeled(client, trigger, label)?,
    };
    if !trigger.position.known {
        answer.events.clear();
    }
    answer.position.known = true;
    answer.events.sort_by_key(|e| e.id);
    Ok(answer)
}

fn failed_runs(client: &Reader, trigger: &StoredGithub) -> Result<Answer, GhError> {
    let repo = &trigger.repo;
    // Bot triggers name `owner/name` without a host: they run against github.com.
    let body = client.get(
        GITHUB_COM,
        format!(
            "repos/{repo}/actions/runs?status=failure&exclude_pull_requests=true&per_page={PAGE}"
        ),
    )?;
    let runs = items(body.get("workflow_runs"))?;
    let mut position = trigger.position.clone();
    let mut events = Vec::new();
    for run in runs {
        let Some(id) = id_of(run) else { continue };
        if id <= position.after || position.seen.contains(&id) {
            continue;
        }
        position.seen.push(id);
        // The repository of the answer: the one of the trigger may be an earlier name.
        let home = run["repository"]["id"].as_u64();
        let own = home.is_some() && run["head_repository"]["id"].as_u64() == home;
        if own && run["status"] == "completed" && run["conclusion"] == "failure" {
            events.push(Found {
                id,
                name: format!("ci_failed-{id}.json"),
                content: json!({
                    "event": "ci_failed",
                    "repo": repo,
                    "run": id,
                    "title": run["display_title"],
                    "branch": run["head_branch"],
                    "url": run["html_url"],
                    "at": run["updated_at"],
                }),
            });
        }
    }
    if !position.known && runs.len() >= PAGE {
        // There are older failures than the page has: they are handled too.
        let oldest = runs.iter().filter_map(id_of).min().unwrap_or(0);
        position.after = position.after.max(oldest);
    }
    position.seen.sort_unstable();
    let over = position.seen.len().saturating_sub(KEEP_SEEN);
    if let Some(newest) = position.seen.drain(..over).next_back() {
        position.after = position.after.max(newest);
    }
    let after = position.after;
    position.seen.retain(|id| *id > after);
    Ok(Answer { position, events })
}

fn labeled(client: &Reader, trigger: &StoredGithub, label: &str) -> Result<Answer, GhError> {
    let repo = &trigger.repo;
    let mut position = trigger.position.clone();
    let after = position.after;
    let mut events: Vec<Found> = Vec::new();
    for page in 1..=MAX_PAGES {
        // Newest first.
        let body = client.get(
            GITHUB_COM,
            format!("repos/{repo}/issues/events?per_page={PAGE}&page={page}"),
        )?;
        let list = items(Some(&body))?;
        for event in list {
            let Some(id) = id_of(event).filter(|id| *id > after) else {
                continue;
            };
            position.after = position.after.max(id);
            let issue = &event["issue"];
            // GitHub labels do not differ by case alone; a pull request is an issue there too.
            let ours = event["event"] == "labeled"
                && (event["label"]["name"].as_str())
                    .is_some_and(|l| l.to_lowercase() == label.to_lowercase())
                && issue.is_object()
                && issue.get("pull_request").is_none_or(Value::is_null);
            // An event that came in between moves the last of a page to the next one.
            if ours && !events.iter().any(|e| e.id == id) {
                events.push(Found {
                    id,
                    name: format!("issue_labeled-{id}.json"),
                    content: json!({
                        "event": "issue_labeled",
                        "repo": repo,
                        "number": issue["number"],
                        "title": issue["title"],
                        "label": event["label"]["name"],
                        "url": issue["html_url"],
                        "at": event["created_at"],
                    }),
                });
            }
        }
        // Not on a 304 alone: after a failed poll, or one of another trigger of the repository, an
        // unchanged page can have events that are new here, and more on the next page.
        let reached = list.iter().filter_map(id_of).any(|id| id <= after);
        if !position.known || reached || list.len() < PAGE {
            break;
        }
    }
    Ok(Answer { position, events })
}

pub(super) fn error_text(repo: &str, e: GhError) -> String {
    match e {
        GhError::GhMissing => "gh is not installed".into(),
        GhError::NotLoggedIn { .. } => "gh is not logged in to GitHub".into(),
        GhError::Offline => "GitHub cannot be reached".into(),
        GhError::RateLimited { .. } => "the rate limit of GitHub is reached".into(),
        GhError::NotFound => format!("{repo} was not found on GitHub with the login of gh"),
        GhError::Other { message } => format!("GitHub could not be polled: {message}"),
    }
}

impl ScriptRegistration {
    /// Takes over the GitHub triggers of a read of the trusted content; the position of one that
    /// stays is kept. `true` when something changed.
    pub(super) fn sync_github(&mut self, triggers: &[GithubTrigger]) -> bool {
        let mut list: Vec<StoredGithub> = Vec::new();
        for t in triggers {
            if !list.iter().any(|s| s.is(t)) {
                let known = self.github.iter().find(|s| s.is(t)).cloned();
                list.push(known.unwrap_or_else(|| StoredGithub::new(t)));
            }
        }
        let changed = list != self.github;
        self.github = list;
        changed
    }

    /// Why the last poll of the trigger failed.
    pub(super) fn github_error(&self, trigger: &GithubTrigger) -> Option<String> {
        let stored = self.github.iter().find(|s| s.is(trigger))?;
        stored.poll.error.clone()
    }

    /// A bot whose registered content has the schedule consent, whatever the file has now.
    fn polled(&self, trusted: &TrustedScripts) -> bool {
        let stored = trusted.get(&self.root).and_then(|f| f.get(&self.path));
        stored.is_some_and(|s| s.sha256 == self.sha256 && s.schedule)
            && github_triggers::is_bot_home(self.root.as_ref())
    }

    /// Notes the answers of a poll: the waits, one alert when polling starts to fail, the
    /// positions. The new events.
    fn answered(
        &mut self,
        answers: Vec<(StoredGithub, Result<Answer, String>)>,
        now: u64,
        alerts: &mut Alerts,
    ) -> Vec<Found> {
        let failing = self.github.iter().any(|t| t.poll.error.is_some());
        let mut events: Vec<Found> = Vec::new();
        for (asked, answer) in answers {
            // Changed meanwhile (removed, or registered anew): the next poll asks again.
            let Some(t) = self.github.iter_mut().find(|t| **t == asked) else {
                continue;
            };
            match answer {
                Ok(answer) => {
                    t.position = answer.position;
                    t.poll.done(now, None);
                    for e in answer.events {
                        if !events.iter().any(|known| known.name == e.name) {
                            events.push(e);
                        }
                    }
                }
                Err(error) => t.poll.done(now, Some(error)),
            }
        }
        let error = self.github.iter().find_map(|t| t.poll.error.clone());
        if let Some(error) = error.filter(|_| !failing) {
            let key = self.key();
            let subject = Subject {
                key: &key,
                dir: &self.root,
                mode: &self.path,
            };
            alerts.add(subject, ScheduleOutcome::Skipped, Some(&error), now);
        }
        events
    }
}

/// A registration to poll and its triggers that are due.
struct Asked {
    reg: ScriptRegistration,
    triggers: Vec<StoredGithub>,
}

/// The config, trust and script as they are after the `gh` calls.
struct Current {
    config: Option<Schedules>,
    trusted: TrustedScripts,
    reading: Reading,
}

/// Ends the poll also when its thread panics.
pub(super) struct Polling(pub(super) Arc<Shared>);

impl Drop for Polling {
    fn drop(&mut self) {
        lock(&self.0.inner).schedules.polling = false;
    }
}

impl Shared {
    pub(super) fn trusted(&self) -> TrustedScripts {
        let home = self.home.as_deref();
        home.map(trusted_scripts).unwrap_or_default()
    }

    /// The GitHub part of a sweep at `now`: starts a poll of the triggers that are due on its own
    /// thread; one poll at a time.
    pub(super) fn sweep_github(self: &Arc<Self>, now: u64) {
        let mut asked: Vec<Asked> = {
            let mut inner = lock(&self.inner);
            let state = &mut inner.schedules;
            if state.halted || state.polling {
                return;
            }
            let asked: Vec<_> = (state.scripts.values())
                .map(|reg| Asked {
                    triggers: (reg.github.iter())
                        .filter(|t| t.poll.due(now))
                        .cloned()
                        .collect(),
                    reg: reg.clone(),
                })
                .filter(|a| !a.triggers.is_empty())
                .collect();
            if asked.is_empty() {
                return;
            }
            state.polling = true;
            asked
        };
        let polling = Polling(Arc::clone(self));
        // Read outside the lock.
        let trusted = self.trusted();
        asked.retain(|a| a.reg.polled(&trusted));
        if asked.is_empty() {
            return;
        }
        thread::spawn(move || {
            for a in asked {
                polling.0.poll_bot(a);
            }
        });
    }

    /// The reads of one poll.
    pub(super) fn github_reader(&self) -> Reader {
        let now = self.clock_ms();
        let inner = lock(&self.inner);
        let state = &inner.schedules;
        Reader::new(state.gh.clone(), state.answers.clone(), now)
    }

    fn poll_bot(self: &Arc<Self>, asked: Asked) {
        let client = self.github_reader();
        let mut answers = Vec::new();
        for trigger in asked.triggers {
            if lock(&self.inner).schedules.halted {
                return;
            }
            let answer = ask(&client, &trigger).map_err(|e| error_text(&trigger.repo, e));
            answers.push((trigger, answer));
        }
        let trusted = self.trusted();
        let current = Current {
            config: configured(self.home.as_deref()),
            reading: script_runs::reading(&asked.reg, &trusted),
            trusted,
        };
        if let Some(due) = self.take_answers(&asked.reg, answers, current) {
            self.run_script(due);
        }
    }

    /// Writes the new events to `inbox/` and the positions to `server.json`; the run to start, if
    /// any.
    fn take_answers(
        &self,
        asked: &ScriptRegistration,
        answers: Vec<(StoredGithub, Result<Answer, String>)>,
        current: Current,
    ) -> Option<ScriptDue> {
        let now = self.clock_ms();
        let mut guard = lock(&self.inner);
        let inner = &mut *guard;
        let state = &mut inner.schedules;
        if state.halted {
            return None;
        }
        let reg = state
            .scripts
            .get_mut(&(asked.root.clone(), asked.path.clone()))
            .filter(|r| r.sha256 == asked.sha256 && r.polled(&current.trusted))?;
        let events = reg.answered(answers, now, &mut state.alerts);
        let mut due = None;
        if !events.is_empty() {
            let files: Vec<_> = (events.iter())
                .map(|e| (e.name.clone(), e.content.to_string()))
                .collect();
            let key = reg.key();
            let busy = state.starting.contains(&key) || reg.running();
            let blocked = match (inbox::write(reg.root.as_ref(), &files), &current.config) {
                (Err(reason), _) => Some(reason),
                (Ok(()), None) => Some("config.json cannot be read".to_owned()),
                (Ok(()), Some(config)) => {
                    if !config.paused && !config.script_enabled(&reg.root, &reg.path) {
                        Some("switched off".to_owned())
                    } else {
                        reg.refusal(&current.reading, config, now, busy)
                    }
                }
            };
            match blocked {
                Some(reason) => reg.skipped(&mut state.alerts, now, &reason),
                None => {
                    state.starting.insert(key);
                    due = Some(reg.due(current.reading, now));
                }
            }
        }
        // On disk before anything starts.
        if !self.persist(inner)
            && let Some(d) = due.take()
        {
            let state = &mut inner.schedules;
            state.starting.remove(&d.key());
            if let Some(reg) = state.scripts.get_mut(&(d.root, d.path)) {
                reg.skipped(&mut state.alerts, now, "server.json could not be written");
            }
        }
        due
    }
}

impl Server {
    /// Replaces the `gh` of the GitHub triggers; tests give a fake before `serve`.
    #[doc(hidden)]
    pub fn set_github_runner(&self, runner: impl Runner + Send + Sync + 'static) {
        lock(&self.shared.inner).schedules.gh = Gh::new(runner);
    }

    /// Whether a poll of GitHub is under way, its run not yet started; for tests. Take it before
    /// `serve`, which consumes the server.
    #[doc(hidden)]
    pub fn github_polling(&self) -> impl Fn() -> bool + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move || lock(&shared.inner).schedules.polling
    }
}
