//! Cleaning up after a worker (#1556, ADR 0027): the server keeps a record of every task
//! worktree `start_agent` created, and removes it, with the terminals of its workers, once their
//! work is over. Nothing is forced; a worktree that stays says why in the `worktree_kept` token
//! of its terminals. The git checks are `poimen_core::finished_worktree`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use poimen_core::finished_worktree::{self as git, Check, Removable};
use poimen_core::remote_git;
use poimen_protocol::{AgentStatus, Event, TerminalStatus, WorkerWorktree};

use crate::{Inner, Server, Shared, TerminalEntry, close_entry, lock, now_millis, tokens_changed};

#[path = "finished_records.rs"]
mod records;
pub(crate) use records::{Finished, is_typed};
use records::{Record, Worker, note_status};

/// How often the sweeper looks.
const SWEEP: Duration = Duration::from_secs(5);
/// How long every worker has been `done` before anything is removed, so whoever waits for the
/// agent has read its status and report (closing a terminal drops its report).
const GRACE_MS: u64 = 120_000;
/// How often a worktree that stays is checked again, and `origin` asked about it.
const CHECK_EVERY_MS: u64 = 60_000;
/// How often and how long `git worktree remove` waits for the closed processes to end.
const REMOVE_TRIES: u32 = 10;
const REMOVE_WAIT: Duration = Duration::from_millis(500);
/// The token that says on a terminal why its worktree stays.
const KEPT: &str = "worktree_kept";
const KEPT_SOURCE: &str = "poimen-worktree";

/// What a sweep does with a record.
enum Verdict {
    /// Nothing to say yet: its workers are not done.
    Wait,
    Keep(String),
    /// No terminal or space is in the way.
    Free,
}

fn canonical(path: &str) -> PathBuf {
    Path::new(path)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(path))
}

/// Whether the terminals and spaces of the server allow removing the record's worktree. Marks a
/// worktree the user opened.
fn verdict(inner: &Inner, record: &mut Record, now_ms: u64) -> Verdict {
    let root = canonical(&record.path);
    let inside = |cwd: &str| !cwd.is_empty() && canonical(cwd).starts_with(&root);
    let listed = |id: &str| inner.terminals.iter().find(|t| t.info.id == id);
    let is_worker = |id: &str| record.workers.iter().any(|w| w.terminal == id);
    let others: Vec<&TerminalEntry> = inner
        .terminals
        .iter()
        .filter(|t| !is_worker(&t.info.id) && inside(&t.info.cwd))
        .collect();
    if others.iter().any(|t| t.info.started_by.is_none()) {
        record.user_opened = true;
    }
    if !record.workers.iter().any(|w| w.done_since.is_some()) {
        return Verdict::Wait;
    }
    let keep = |reason: &str| Verdict::Keep(reason.to_owned());
    if record.user_opened {
        return keep("you opened a terminal in it");
    }
    if !others.is_empty() {
        return keep("a terminal that is not its worker's is open in it");
    }
    let mut waiting = false;
    for worker in &record.workers {
        let Some(entry) = listed(&worker.terminal) else {
            continue;
        };
        let Some(since) = worker.done_since else {
            return keep("a terminal in it still works");
        };
        waiting |= now_ms.saturating_sub(since) < GRACE_MS;
        // Its starter is busy and was not told of the report yet.
        let unread = entry.info.report.as_ref().is_some_and(|r| !r.notified)
            && entry
                .info
                .started_by
                .as_deref()
                .and_then(listed)
                .is_some_and(|starter| {
                    starter.info.agent.as_ref().is_some_and(|a| {
                        matches!(a.status, AgentStatus::Working | AgentStatus::Blocked)
                    })
                });
        waiting |= unread;
        if entry.info.status == TerminalStatus::Exited {
            continue;
        }
        if entry.last_typed_ms.is_some_and(|typed| typed > since) {
            return keep("a terminal got input after its agent was done");
        }
        if entry.stream.has_draft() {
            return keep("a terminal has a prompt that was not sent");
        }
        let busy = entry
            .info
            .records
            .iter()
            .any(|r| matches!(r.status, AgentStatus::Working | AgentStatus::Blocked));
        if busy {
            return keep("a task in one of its terminals still works");
        }
    }
    // A worker that ended without ever reporting (its start failed) says nothing.
    let last = record
        .workers
        .iter()
        .rev()
        .find(|w| w.reported || listed(&w.terminal).is_some());
    match last.and_then(|w| w.done_since) {
        None => return keep("its last worker did not finish"),
        Some(since) => waiting |= now_ms.saturating_sub(since) < GRACE_MS,
    }
    if inner
        .layout
        .spaces
        .iter()
        .any(|s| !record.spaces.contains(&s.id) && inside(&s.cwd))
    {
        return keep("a space is open on it");
    }
    if waiting {
        Verdict::Wait
    } else {
        Verdict::Free
    }
}

/// Sets or removes the `worktree_kept` token of the record's terminals.
fn say(shared: &Shared, inner: &mut Inner, record: &Record, reason: Option<&str>) -> bool {
    let root = canonical(&record.path);
    let mut changed = false;
    for entry in &mut inner.terminals {
        let theirs = record.workers.iter().any(|w| w.terminal == entry.info.id)
            || (!entry.info.cwd.is_empty() && canonical(&entry.info.cwd).starts_with(&root));
        if !theirs || entry.info.tokens.get(KEPT).map(String::as_str) == reason {
            continue;
        }
        let value = reason.map(str::to_owned);
        entry.report_tokens(
            Instant::now(),
            KEPT_SOURCE,
            BTreeMap::from([(KEPT.to_owned(), value)]),
            None,
        );
        tokens_changed(shared, entry);
        changed = true;
    }
    changed
}

/// Closes the workers' terminals with their tabs, then the spaces made for them that are empty.
fn close_workers(shared: &Shared, inner: &mut Inner, record: &Record) {
    for worker in &record.workers {
        let Some(index) = inner
            .terminals
            .iter()
            .position(|t| t.info.id == worker.terminal)
        else {
            continue;
        };
        let entry = inner.terminals.remove(index);
        close_entry(shared, entry);
        for event in inner.layout.remove_terminal(&worker.terminal) {
            shared.publish(event);
        }
    }
    for space in &record.spaces {
        if inner.terminals.iter().any(|t| &t.info.space_id == space) {
            continue;
        }
        // Already closed, with the last tab or by the user.
        let Ok(events) = inner.layout.remove_space(space) else {
            continue;
        };
        for event in events {
            shared.publish(event);
        }
        shared.publish(Event::SpaceClosed {
            space_id: space.clone(),
        });
    }
    shared.persist(inner);
}

impl Shared {
    /// A terminal was created for a worker in a task worktree: a worktree this start made gets a
    /// record, and a worker in a worktree that has one joins it. Any other worktree is not
    /// poimen's to remove.
    pub(crate) fn worker_started(
        &self,
        terminal_id: &str,
        space_id: &str,
        worktree: &WorkerWorktree,
    ) {
        // Compared canonical; git gets the path as given (it cannot read `\\?\` of Windows).
        let (path, given) = (canonical(&worktree.path), Path::new(&worktree.path));
        let finished = &self.finished;
        let _one = lock(&finished.starting);
        let here: Vec<String> = lock(&finished.state)
            .records
            .iter()
            .filter(|r| canonical(&r.path) == path)
            .map(|r| r.id.clone())
            .collect();
        let sandboxes = self.sandbox_records();
        // Without an answer the record stays and the worker joins it: the sweep asks again.
        let (stale, known): (Vec<String>, Vec<String>) = here
            .into_iter()
            .partition(|id| git::is_marked(&sandboxes, given, id) == Ok(false));
        let new = if known.is_empty() && worktree.created {
            self.mark_new(worktree)
        } else {
            None
        };
        // Read again: a sweep may have changed or forgotten a record meanwhile.
        let mut state = lock(&finished.state);
        state.records.retain(|r| !stale.contains(&r.id));
        let joined = new.as_ref().map(|r| &r.id).or(known.first()).cloned();
        state.records.extend(new);
        let Some(index) = state
            .records
            .iter()
            .position(|r| Some(&r.id) == joined.as_ref())
        else {
            return;
        };
        let record = &mut state.records[index];
        if worktree.new_space {
            record.spaces.push(space_id.to_owned());
        }
        record.torn_down = false;
        record.teardown_failed = None;
        record.workers.push(Worker {
            terminal: terminal_id.to_owned(),
            reported: false,
            done_since: None,
        });
        if let Err(e) = finished.save(&state) {
            self.log("worktree", &format!("the record was not saved: {e}"));
        }
    }

    /// The record of a worktree this start made, which is marked with its id.
    fn mark_new(&self, worktree: &WorkerWorktree) -> Option<Record> {
        let id = self.secret_id("w");
        match git::mark(&self.sandbox_records(), Path::new(&worktree.path), &id) {
            Ok(marked) => Some(Record {
                id,
                path: worktree.path.clone(),
                branch: marked.branch,
                start: marked.start,
                pushed: None,
                spaces: Vec::new(),
                workers: Vec::new(),
                user_opened: false,
                torn_down: false,
                teardown_failed: None,
            }),
            Err(e) => {
                self.log("worktree", &format!("not cleaned up later: {e}"));
                None
            }
        }
    }

    /// One pass at `now_ms` over the records.
    pub(crate) fn finished_sweep(&self, now_ms: u64) {
        let _one = lock(&self.finished.sweeping);
        let enabled = self.home.as_deref().is_none_or(git::enabled_in);
        let ids: Vec<String> = lock(&self.finished.state)
            .records
            .iter()
            .map(|r| r.id.clone())
            .collect();
        for id in ids {
            self.sweep_record(&id, enabled, now_ms);
        }
    }

    /// The record `id` as it is now.
    fn record(&self, id: &str) -> Option<Record> {
        lock(&self.finished.state)
            .records
            .iter()
            .find(|r| r.id == id)
            .cloned()
    }

    /// Changes the record `id` and saves the records when it differs afterwards.
    fn change_record(&self, id: &str, change: impl FnOnce(&mut Record)) {
        let mut state = lock(&self.finished.state);
        let Some(record) = state.records.iter_mut().find(|r| r.id == id) else {
            return;
        };
        let before = record.clone();
        change(record);
        if *record != before
            && let Err(e) = self.finished.save(&state)
        {
            self.log("worktree", &format!("the record was not saved: {e}"));
        }
    }

    fn forget(&self, id: &str) {
        let mut state = lock(&self.finished.state);
        state.records.retain(|r| r.id != id);
        state.asked.remove(id);
        if let Err(e) = self.finished.save(&state) {
            self.log("worktree", &format!("the records were not saved: {e}"));
        }
    }

    /// Shows `reason` on the record's terminals, or takes it away.
    fn kept(&self, id: &str, reason: Option<&str>) {
        let mut inner = lock(&self.inner);
        let Some(record) = self.record(id) else {
            return;
        };
        if say(self, &mut inner, &record, reason) {
            self.persist(&inner);
        }
    }

    /// The verdict about the terminals, with what it learned written to the record.
    fn judge(&self, inner: &Inner, id: &str, now_ms: u64) -> Option<(Verdict, Record)> {
        // What the agents report now, also of one that reported before the server started.
        for entry in &inner.terminals {
            if let Some(agent) = &entry.info.agent {
                let mut state = lock(&self.finished.state);
                if note_status(&mut state, &entry.info.id, agent.status, now_ms) {
                    let _ = self.finished.save(&state);
                }
            }
        }
        let mut record = self.record(id)?;
        let verdict = verdict(inner, &mut record, now_ms);
        if record.user_opened {
            self.change_record(id, |r| r.user_opened = true);
        }
        Some((verdict, record))
    }

    fn sweep_record(&self, id: &str, enabled: bool, now_ms: u64) {
        let Some(record) = self.record(id) else {
            return;
        };
        let path = PathBuf::from(&record.path);
        let sandboxes = self.sandbox_records();
        match git::is_marked(&sandboxes, &path, id) {
            Ok(true) => {}
            // Removed by someone else, or another worktree took its place.
            Ok(false) => {
                self.kept(id, None);
                self.forget(id);
                return;
            }
            // Nothing is known: the next sweep asks again.
            Err(_) => return,
        }
        // Remembered while it is there: the remote may delete the branch before the next look.
        if let Some(head) = record
            .branch
            .as_deref()
            .and_then(|b| git::tracking_head(&sandboxes, &path, b))
        {
            self.change_record(id, |r| r.pushed = Some(head));
        }
        if !enabled {
            self.kept(id, None);
            return;
        }
        let judged = {
            let inner = lock(&self.inner);
            self.judge(&inner, id, now_ms)
        };
        let record = match judged {
            Some((Verdict::Free, record)) => record,
            Some((Verdict::Keep(reason), _)) => return self.kept(id, Some(&reason)),
            Some((Verdict::Wait, _)) => return self.kept(id, None),
            None => return,
        };
        match self.check_worktree(&record, &path, now_ms) {
            Ok(removable) => self.remove_worktree(id, &path, &removable, now_ms),
            Err(reason) => self.kept(id, Some(&reason)),
        }
    }

    /// The git side: the worktree's own state, whether its work is over, then the project's
    /// teardown and the state once more, since a teardown may write.
    fn check_worktree(
        &self,
        record: &Record,
        path: &Path,
        now_ms: u64,
    ) -> Result<Removable, String> {
        let check = Check {
            path,
            branch: record.branch.as_deref(),
            start: &record.start,
            pushed: record.pushed.as_deref(),
        };
        let last = lock(&self.finished.state)
            .asked
            .get(&record.id)
            .filter(|(at, _)| now_ms.saturating_sub(*at) < CHECK_EVERY_MS)
            .map(|(_, answer)| answer.clone());
        let removable = match last {
            // A worktree that stays is not read again every few seconds.
            Some(Err(reason)) => return Err(reason),
            Some(Ok(())) => git::check_local(&self.sandbox_records(), &check)?,
            None => {
                let sandboxes = self.sandbox_records();
                let answer = git::check_local(&sandboxes, &check).and_then(|removable| {
                    git::check_finished(&sandboxes, &check).map(|()| removable)
                });
                match &answer {
                    // No answer from origin: not remembered, so the next sweep asks again.
                    Err(reason) if remote_git::timed_out(reason) => {
                        self.log("worktree", &format!("kept {}: {reason}", path.display()));
                    }
                    _ => {
                        lock(&self.finished.state).asked.insert(
                            record.id.clone(),
                            (now_ms, answer.as_ref().map(|_| ()).map_err(Clone::clone)),
                        );
                    }
                }
                answer?
            }
        };
        if let Some(reason) = &record.teardown_failed {
            return Err(reason.clone());
        }
        if record.torn_down {
            return Ok(removable);
        }
        // Read now, not before `origin` was asked.
        let sandboxes = self.sandbox_records();
        if let Err(reason) = git::teardown(&sandboxes, self.home.as_deref(), &removable.root, path)
        {
            self.change_record(&record.id, |r| r.teardown_failed = Some(reason.clone()));
            return Err(reason);
        }
        self.change_record(&record.id, |r| r.torn_down = true);
        git::check_local(&self.sandbox_records(), &check)
    }

    fn remove_worktree(&self, id: &str, path: &Path, removable: &Removable, now_ms: u64) {
        {
            // Judged again under the lock the terminals are closed with: an agent may have got
            // new work meanwhile, and a terminal that starts now may work in the worktree.
            let mut inner = self.lock_after_starts(|_| true);
            match self.judge(&inner, id, now_ms) {
                Some((Verdict::Free, record)) => close_workers(self, &mut inner, &record),
                _ => return,
            }
        }
        let mut tries = 1;
        let removed = loop {
            match git::remove(&self.sandbox_records(), path, removable) {
                Err(_) if tries < REMOVE_TRIES => {
                    tries += 1;
                    thread::sleep(REMOVE_WAIT);
                }
                other => break other,
            }
        };
        match removed {
            Ok(note) => {
                let note = note.map(|n| format!("; {n}")).unwrap_or_default();
                self.log(
                    "worktree",
                    &format!("removed the finished worktree {}{note}", path.display()),
                );
                self.forget(id);
            }
            Err(e) => {
                self.log("worktree", &format!("kept {}: {e}", path.display()));
                // Tried again with the next question to origin.
                lock(&self.finished.state)
                    .asked
                    .insert(id.to_owned(), (now_ms, Err(e)));
            }
        }
    }
}

impl Server {
    /// The sweep of finished worktrees as a function of `now_ms`; for tests, which have no clock
    /// to wait for and give `serve` the server.
    #[doc(hidden)]
    pub fn finished_sweeper(&self) -> impl Fn(u64) + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move |now_ms| shared.finished_sweep(now_ms)
    }
}

pub(crate) fn spawn_sweeper(shared: &Arc<Shared>) {
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        loop {
            thread::sleep(SWEEP);
            shared.finished_sweep(now_millis());
        }
    });
}
