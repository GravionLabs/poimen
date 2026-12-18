//! The event triggers of trusted gh-aw workflows (#2193): while a workflow is switched on the
//! server polls its repository with the user's `gh`, as for the triggers of bots (`github.rs`).
//! An event starts one triggered run with the issue or pull request as its context, only when its
//! actor has write access to the repository, and under the limits of a schedule. The positions are
//! in `server.json` before the run starts and only move forward; a poll that fails moves nothing.
//! Events older than the grace time of a schedule are dropped.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use poimen_core::gh_aw_events::{self, Action, EventTrigger, Happened, Sources};
use poimen_core::github::{Client, GhError, Repo};
use poimen_core::schedules::{GRACE_MS, Schedules};
use poimen_core::script_trust::TrustedScripts;
use poimen_protocol::ScheduleOutcome;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::alerts::{Alerts, Subject};
use super::configured;
use super::github::{Gh, MAX_PAGES, PAGE, Poll, Polling, error_text, get, id_of, items};
use super::script_runs::{self, Reading, ScriptDue};
use super::scripts::ScriptRegistration;
use crate::{Shared, lock};

/// The actors whose access one poll asks for; the events from the first one past it wait for the
/// next poll.
const MAX_ACTORS: usize = 10;

/// The repository a workflow watches and what of it is handled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredEvents {
    host: String,
    owner: String,
    name: String,
    #[serde(default)]
    position: Position,
    #[serde(skip)]
    poll: Poll,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Position {
    /// The first poll was made: later events start runs.
    #[serde(default)]
    known: bool,
    /// Every new issue or pull request up to this number is handled.
    #[serde(default)]
    opened: u64,
    /// Every comment up to this id is handled.
    #[serde(default)]
    comments: u64,
    /// Every issue event up to this id is handled.
    #[serde(default)]
    actions: u64,
}

impl StoredEvents {
    pub(super) fn repo(&self) -> Repo {
        Repo {
            host: self.host.clone(),
            owner: self.owner.clone(),
            name: self.name.clone(),
        }
    }

    /// Why the last poll failed.
    pub(super) fn error(&self) -> Option<String> {
        self.poll.error.clone()
    }
}

/// An event a trigger fires on.
struct Fired {
    event: Happened,
    /// What it is, in words.
    text: String,
    /// The actor has write access.
    allowed: bool,
}

impl Position {
    /// Takes `event` and every later one of its source back: the next poll reads them again.
    fn hold(&mut self, event: &Happened) {
        let position = match event.action {
            Action::Opened => &mut self.opened,
            Action::Comment(_) => &mut self.comments,
            Action::Did { .. } => &mut self.actions,
        };
        *position = (*position).min(event.id.saturating_sub(1));
    }
}

struct Answer {
    position: Position,
    /// Oldest first; none at the first poll.
    fired: Vec<Fired>,
}

/// The entries of `path` newer than `after` by `key`, newest first; only the first page at the
/// first poll.
fn newer(
    client: &Client<Gh>,
    host: &str,
    path: &str,
    key: &str,
    after: u64,
    known: bool,
) -> Result<Vec<Value>, GhError> {
    let id = |v: &Value| v.get(key).and_then(Value::as_u64);
    let sep = if path.contains('?') { '&' } else { '?' };
    let mut out: Vec<Value> = Vec::new();
    for page in 1..=MAX_PAGES {
        let body = get(
            client,
            host,
            format!("{path}{sep}per_page={PAGE}&page={page}"),
        )?;
        let list = items(Some(&body))?;
        for item in list {
            // An entry that came in between moves the last of a page to the next one.
            let new = id(item).is_some_and(|i| i > after);
            if new && !out.iter().any(|o| id(o) == id(item)) {
                out.push(item.clone());
            }
        }
        let reached = list.iter().filter_map(id).any(|i| i <= after);
        if !known || reached || list.len() < PAGE {
            break;
        }
    }
    Ok(out)
}

/// The new events of the sources the triggers need, and the position after them.
fn happenings(
    client: &Client<Gh>,
    repo: &Repo,
    sources: Sources,
    from: &Position,
    now: u64,
) -> Result<(Position, Vec<Happened>), GhError> {
    let (host, slug) = (&repo.host, format!("{}/{}", repo.owner, repo.name));
    let known = from.known;
    let fresh = |e: &Happened| !e.bot && now.saturating_sub(e.at_ms) <= GRACE_MS;
    let mut position = from.clone();
    position.known = true;
    let mut found = Vec::new();
    if sources.opened {
        let path = format!("repos/{slug}/issues?state=all&sort=created&direction=desc");
        let list = newer(client, host, &path, "number", from.opened, known)?;
        for item in &list {
            let number = item["number"].as_u64().unwrap_or_default();
            position.opened = position.opened.max(number);
            found.extend(gh_aw_events::opened(item).filter(|e| known && fresh(e)));
        }
    }
    if sources.comments {
        let path = format!("repos/{slug}/issues/comments?sort=created&direction=desc");
        let list = newer(client, host, &path, "id", from.comments, known)?;
        let mut issues: BTreeMap<u64, Value> = BTreeMap::new();
        for comment in &list {
            position.comments = position.comments.max(id_of(comment).unwrap_or_default());
            // Only a command needs the issue of its comment.
            let command = comment["body"]
                .as_str()
                .is_some_and(|b| b.trim_start().starts_with('/'));
            let number = comment["issue_url"]
                .as_str()
                .and_then(|u| u.rsplit('/').next())
                .and_then(|n| n.parse::<u64>().ok());
            // A comment that starts nothing must not fail the poll over its issue.
            let by_bot = comment["user"]["type"] == "Bot";
            let recent = gh_aw_events::at_ms(&comment["created_at"])
                .is_some_and(|at| now.saturating_sub(at) <= GRACE_MS);
            let (true, true, Some(number)) = (known, command && recent && !by_bot, number) else {
                continue;
            };
            let issue = match issues.entry(number) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => {
                    match get(client, host, format!("repos/{slug}/issues/{number}")) {
                        Ok(issue) => new.insert(issue),
                        // Deleted or moved since the comment.
                        Err(GhError::NotFound) => continue,
                        Err(e) => return Err(e),
                    }
                }
            };
            found.extend(gh_aw_events::commented(comment, issue).filter(fresh));
        }
    }
    if sources.actions {
        let path = format!("repos/{slug}/issues/events");
        let list = newer(client, host, &path, "id", from.actions, known)?;
        for event in &list {
            position.actions = position.actions.max(id_of(event).unwrap_or_default());
            found.extend(gh_aw_events::acted(event).filter(|e| known && fresh(e)));
        }
    }
    found.sort_by_key(|e| (e.at_ms, matches!(e.action, Action::Did { .. }), e.id));
    Ok((position, found))
}

/// The role and permission of `login` in the repository; none of an unknown user.
fn access(client: &Client<Gh>, repo: &Repo, login: &str) -> Result<(String, String), GhError> {
    let none = || (String::new(), "none".to_owned());
    // It goes into the path of the request.
    let plain = !login.is_empty()
        && login
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
    if !plain {
        return Ok(none());
    }
    let path = format!(
        "repos/{}/{}/collaborators/{login}/permission",
        repo.owner, repo.name
    );
    match get(client, &repo.host, path) {
        Ok(body) => {
            let text = |key: &str| body[key].as_str().unwrap_or_default().to_owned();
            Ok((text("role_name"), text("permission")))
        }
        Err(GhError::NotFound) => Ok(none()),
        Err(e) => Err(e),
    }
}

fn ask(
    client: &Client<Gh>,
    stored: &StoredEvents,
    triggers: &[EventTrigger],
    now: u64,
) -> Result<Answer, GhError> {
    let repo = stored.repo();
    let sources = triggers
        .iter()
        .fold(Sources::default(), |s, t| s.or(t.sources()));
    let (mut position, found) = happenings(client, &repo, sources, &stored.position, now)?;
    let mut actors: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut fired = Vec::new();
    let mut found = found.into_iter();
    for event in found.by_ref() {
        let matched: Vec<(&EventTrigger, String)> = (triggers.iter())
            .filter_map(|t| Some((t, t.matches(&event)?)))
            .collect();
        let Some((_, text)) = matched.first() else {
            continue;
        };
        if !actors.contains_key(&event.actor) {
            if actors.len() >= MAX_ACTORS {
                position.hold(&event);
                break;
            }
            let found = access(client, &repo, &event.actor)?;
            actors.insert(event.actor.clone(), found);
        }
        let (role, permission) = &actors[&event.actor];
        fired.push(Fired {
            allowed: matched.iter().any(|(t, _)| t.allows(role, permission)),
            text: text.clone(),
            event,
        });
    }
    // What the loop did not reach.
    found.for_each(|event| position.hold(&event));
    Ok(Answer { position, fired })
}

/// The config, trust and script as they are after the `gh` calls.
struct Current {
    config: Option<Schedules>,
    trusted: TrustedScripts,
    reading: Reading,
}

impl ScriptRegistration {
    /// Watches `repo` for the event triggers of a read of the trusted content; the position of
    /// the same repository is kept. `true` when something changed.
    pub(super) fn sync_events(&mut self, repo: Option<&Repo>, triggers: &[EventTrigger]) -> bool {
        let next = repo.filter(|_| !triggers.is_empty()).map(|repo| {
            match self.events.as_ref().filter(|e| e.repo() == *repo) {
                Some(known) => known.clone(),
                None => StoredEvents {
                    host: repo.host.clone(),
                    owner: repo.owner.clone(),
                    name: repo.name.clone(),
                    ..StoredEvents::default()
                },
            }
        });
        let changed = next != self.events;
        self.events = next;
        changed
    }

    /// The registered content has the schedule consent, whatever the file has now.
    fn consented(&self, trusted: &TrustedScripts) -> bool {
        let stored = trusted.get(&self.root).and_then(|f| f.get(&self.path));
        stored.is_some_and(|s| s.sha256 == self.sha256 && s.schedule)
    }

    fn alert(&self, alerts: &mut Alerts, reason: &str, now: u64) {
        let key = self.key();
        let subject = Subject {
            key: &key,
            dir: &self.root,
            mode: &self.path,
        };
        alerts.add(subject, ScheduleOutcome::Skipped, Some(reason), now);
    }
}

impl Shared {
    /// The event part of a sweep at `now`: starts a poll of the workflows that are due, on the
    /// thread the bots use too; one poll at a time.
    pub(super) fn sweep_events(self: &Arc<Self>, now: u64) {
        let mut asked: Vec<ScriptRegistration> = {
            let mut inner = lock(&self.inner);
            let state = &mut inner.schedules;
            if state.halted || state.polling {
                return;
            }
            let asked: Vec<_> = (state.scripts.values())
                .filter(|r| r.events.as_ref().is_some_and(|e| e.poll.due(now)))
                .cloned()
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
        asked.retain(|r| r.consented(&trusted));
        if asked.is_empty() {
            return;
        }
        thread::spawn(move || {
            for reg in asked {
                polling.0.poll_workflow(reg);
            }
        });
    }

    fn poll_workflow(self: &Arc<Self>, asked: ScriptRegistration) {
        let Some(stored) = asked.events.clone() else {
            return;
        };
        let gh = {
            let inner = lock(&self.inner);
            if inner.schedules.halted {
                return;
            }
            inner.schedules.gh.clone()
        };
        let reading = script_runs::reading(&asked, &self.trusted());
        if reading.events.is_empty() {
            return;
        }
        // Only uncached reads: the cache directory is never used.
        let client = Client::new(gh, PathBuf::new());
        let answer = ask(&client, &stored, &reading.events, self.clock_ms())
            .map_err(|e| error_text(&format!("{}/{}", stored.owner, stored.name), e));
        let trusted = self.trusted();
        let current = Current {
            config: configured(self.home.as_deref()),
            reading: script_runs::reading(&asked, &trusted),
            trusted,
        };
        if let Some(due) = self.take_events(&asked, &stored, answer, current) {
            self.run_script(due);
        }
    }

    /// Writes the position to `server.json`; the run to start, if any.
    fn take_events(
        &self,
        asked: &ScriptRegistration,
        stored: &StoredEvents,
        answer: Result<Answer, String>,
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
            .filter(|r| r.sha256 == asked.sha256 && r.consented(&current.trusted))?;
        // Switched off or watching another repository meanwhile: the next poll asks again.
        let watched = reg.events.as_mut().filter(|e| *e == stored)?;
        let answer = match answer {
            Ok(answer) => answer,
            Err(error) => {
                let failing = watched.poll.error.is_some();
                watched.poll.done(now, Some(error.clone()));
                if !failing {
                    reg.alert(&mut state.alerts, &error, now);
                }
                self.persist(inner);
                return None;
            }
        };
        watched.position = answer.position;
        watched.poll.done(now, None);
        let repository = format!("{}/{}", watched.owner, watched.name);
        let mut due: Option<ScriptDue> = None;
        let mut denied = None;
        for fired in answer.fired {
            let Fired {
                event,
                text,
                allowed,
            } = fired;
            if !allowed {
                denied = Some(format!(
                    "{text}: not run, {} has no write access",
                    event.actor
                ));
                continue;
            }
            let key = reg.key();
            // One run at a time: the other events of this poll are recorded as skipped.
            let busy = due.is_some() || state.starting.contains(&key) || reg.running();
            let blocked = match &current.config {
                None => Some("config.json cannot be read".to_owned()),
                Some(config) if !config.script_enabled(&reg.root, &reg.path) => {
                    Some("switched off".to_owned())
                }
                Some(config) if config.paused => Some("paused".to_owned()),
                Some(config) => (current.reading.blocked.clone())
                    .or_else(|| {
                        gh_aw_events::refusal(&current.reading.prompt, event.pull)
                            .map(str::to_owned)
                    })
                    .or_else(|| reg.limit_reached(config, reg.runs_of_the_day(now), busy)),
            };
            match blocked {
                // Not the last result: a run of this poll may already be the newer one.
                Some(reason) if due.is_some() => {
                    reg.alert(&mut state.alerts, &format!("{text}: {reason}"), now);
                }
                Some(reason) => {
                    reg.skipped(&mut state.alerts, now, &format!("{text}: {reason}"));
                    reg.last_trigger = Some(text);
                }
                None => {
                    let context =
                        gh_aw_events::context(&event, &repository, &current.reading.prompt);
                    let mut run = reg.due(current.reading.for_run(), now);
                    run.event = Some(context);
                    state.starting.insert(key);
                    reg.last_trigger = Some(text);
                    due = Some(run);
                }
            }
        }
        if due.is_none()
            && let Some(denied) = denied
        {
            reg.last_trigger = Some(denied);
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
