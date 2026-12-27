//! The watch of a space on its pull request (#2581, ADR 0040): while the server runs it reads the
//! pull request with the user's `gh`, every [`POLL_MS`](super::github::POLL_MS) like a bot
//! trigger, and ends the watch when the pull request is closed, merged, not found or from a fork.
//! The delivery ends it too, when a cap of prompts is reached.
//! `gh` runs outside the `inner` lock; what it answered counts only while the watch it was asked
//! for is still the stored one. The error and the next poll time are in memory only.
//!
//! A poll also reads `mergeable`, the checks of the head commit and, in [`review`], the review
//! comments and reviews; what follows from them is in [`deliver`].

mod deliver;
mod notes;
mod review;

use std::path::Path;
use std::sync::Arc;
use std::thread;

use poimen_core::github::{GhError, repo_of};
use poimen_core::pr_watch::{Event, checks_failed};
use poimen_protocol::{ErrorCode, PrWatchAck, PrWatchEnd, PrWatchInfo, PrWatchList, PrWatchSet};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::conditional::Reader;
use super::github::{PAGE, Poll, Polling, error_text};
use crate::{ApiResult, Inner, Shared, lock};

pub(crate) use notes::Notes;

/// A watch, as `server.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredPrWatch {
    pub(crate) space_id: String,
    pub(crate) host: String,
    /// `owner/name`.
    pub(crate) repo: String,
    pub(crate) number: u64,
    pub(crate) since_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) ended: Option<PrWatchEnd>,
    /// The events prompted for `head`, as [`Event::key`] names them. Never `review`, which does
    /// not depend on the head commit: see `review`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) prompted: Vec<String>,
    /// The prompts of the watch.
    #[serde(default)]
    pub(crate) prompts: u32,
    /// The prompts for `head`.
    #[serde(default)]
    pub(crate) head_prompts: u32,
    #[serde(default, skip_serializing_if = "review::Stored::is_empty")]
    pub(super) review: review::Stored,
    #[serde(skip)]
    pub(super) poll: Poll,
    #[serde(skip)]
    delivery: Delivery,
}

/// What of the delivery is in memory only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Delivery {
    /// The checks of `head` failed at the last poll that read them.
    checks_failed: bool,
    /// The pull request conflicted with its base when GitHub last said so for `head`.
    conflict: bool,
    /// Why the prompt that is due was not typed at the last sweep.
    waiting: Option<String>,
    /// No delivery before this time; with the reason of the start gate when that refused.
    hold: Option<(u64, Option<String>)>,
    /// Why the last delivery failed.
    error: Option<String>,
    /// The failure was the write to the terminal: the prompt is marked and not due any more.
    typing_failed: bool,
}

impl StoredPrWatch {
    /// The event to prompt now: the first of [`Event::ALL`] that is due.
    fn due(&self) -> Option<Event> {
        if self.ended.is_some() {
            return None;
        }
        let unprompted = |e: Event| !self.prompted.iter().any(|p| p == e.key());
        Event::ALL.into_iter().find(|&event| match event {
            Event::Conflict => self.delivery.conflict && unprompted(event),
            Event::Checks => self.delivery.checks_failed && unprompted(event),
            Event::Review => self.review.due,
        })
    }

    /// Whether `other` is this watch and not one that replaced it.
    fn same(&self, other: &Self) -> bool {
        (&self.host, &self.repo, self.number, self.since_ms)
            == (&other.host, &other.repo, other.number, other.since_ms)
    }

    fn info(&self, inner: &Inner) -> PrWatchInfo {
        let terminals = inner.terminals.iter().map(|t| &t.info);
        // A failed delivery of a prompt that was dropped since is no error any more.
        let due = self.due().is_some();
        let delivery =
            (self.delivery.error.as_ref()).filter(|_| due || self.delivery.typing_failed);
        PrWatchInfo {
            space_id: self.space_id.clone(),
            host: self.host.clone(),
            repo: self.repo.clone(),
            number: self.number,
            since_ms: self.since_ms,
            head: self.head.clone(),
            ended: self.ended,
            error: self.poll.error.clone().or_else(|| delivery.cloned()),
            terminal_id: deliver::agent_of(terminals, &self.space_id).map(|t| t.id.clone()),
            prompts: self.prompts,
            waiting: self.delivery.waiting.clone().filter(|_| due),
        }
    }
}

/// What the server reads of a pull request. A missing key is another shape, not a `null`, except
/// for `mergeable`: without the key it reads as `null`.
#[derive(Deserialize)]
struct Pull {
    head: Head,
    base: Base,
    merged: bool,
    state: String,
    /// `null` while GitHub has not computed it.
    mergeable: Option<bool>,
}

#[derive(Deserialize)]
struct Head {
    sha: String,
    /// `null` when the repository of the head is gone.
    #[serde(deserialize_with = "Option::deserialize")]
    repo: Option<PullRepo>,
}

#[derive(Deserialize)]
struct Base {
    repo: PullRepo,
}

#[derive(Deserialize)]
struct PullRepo {
    id: u64,
}

/// What a read of the pull request says about the watch.
enum Seen {
    Ended(PrWatchEnd),
    Open {
        head: String,
        mergeable: Option<bool>,
    },
}

fn seen(body: &Value) -> Result<Seen, GhError> {
    let pull = Pull::deserialize(body).map_err(|e| GhError::Other {
        message: format!("the answer has an unknown shape: {e}"),
    })?;
    // The fork check comes first: nothing else of a pull request from a fork is used.
    Ok(
        if pull.head.repo.is_none_or(|r| r.id != pull.base.repo.id) {
            Seen::Ended(PrWatchEnd::Fork)
        } else if pull.merged {
            Seen::Ended(PrWatchEnd::Merged)
        } else if pull.state == "closed" {
            Seen::Ended(PrWatchEnd::Closed)
        } else {
            Seen::Open {
                head: pull.head.sha,
                mergeable: pull.mergeable,
            }
        },
    )
}

fn invalid(reason: &str) -> (ErrorCode, String) {
    (ErrorCode::InvalidParams, reason.to_owned())
}

fn unknown_space(id: &str) -> (ErrorCode, String) {
    (ErrorCode::NotFound, format!("no space {id}"))
}

/// Whether `part` of a repository may stand in a path of the GitHub API.
fn plain(part: &str) -> bool {
    !part.is_empty()
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn directory_of(shared: &Shared, space_id: &str) -> Result<String, (ErrorCode, String)> {
    let inner = lock(&shared.inner);
    let space = inner.layout.spaces.iter().find(|s| s.id == space_id);
    space
        .map(|s| s.cwd.clone())
        .ok_or_else(|| unknown_space(space_id))
}

/// A fresh watch of the space on the pull request `number` of the repository behind `origin` of
/// its directory. Runs `git`: not under the lock.
fn new_watch(
    shared: &Shared,
    space_id: &str,
    number: u64,
) -> Result<StoredPrWatch, (ErrorCode, String)> {
    let dir = directory_of(shared, space_id)?;
    if number == 0 {
        return Err(invalid("0 is no pull request number"));
    }
    if dir.is_empty() || !Path::new(&dir).is_dir() {
        return Err(invalid("the space has no directory"));
    }
    let repo = repo_of(Path::new(&dir))
        .ok_or_else(|| invalid("origin of the space's directory is no GitHub repository"))?;
    if ![&repo.host, &repo.owner, &repo.name]
        .iter()
        .all(|p| plain(p))
    {
        return Err(invalid(
            "the repository of origin has a character that is not allowed",
        ));
    }
    Ok(StoredPrWatch {
        space_id: space_id.to_owned(),
        host: repo.host,
        repo: format!("{}/{}", repo.owner, repo.name),
        number,
        since_ms: shared.clock_ms(),
        head: None,
        ended: None,
        prompted: Vec::new(),
        prompts: 0,
        head_prompts: 0,
        review: review::Stored::default(),
        poll: Poll::default(),
        delivery: Delivery::default(),
    })
}

/// `pr_watch.set`: switches the watch of a space on (a new one replaces the former) or off.
pub(super) fn set(shared: &Shared, params: PrWatchSet) -> ApiResult {
    let id = params.space_id;
    let watch = params
        .number
        .map(|number| new_watch(shared, &id, number))
        .transpose()?;
    let mut inner = lock(&shared.inner);
    // The space may have been closed while `git` ran.
    if !inner.layout.spaces.iter().any(|s| s.id == id) {
        return Err(unknown_space(&id));
    }
    let watches = &mut inner.schedules.pr_watches;
    let former = match watch {
        Some(watch) => watches.insert(id.clone(), watch),
        None => match watches.remove(&id) {
            Some(former) => Some(former),
            // Off already: nothing to write.
            None => return Ok(answer(&inner)),
        },
    };
    if !shared.persist(&inner) {
        let watches = &mut inner.schedules.pr_watches;
        match former {
            Some(former) => watches.insert(id, former),
            None => watches.remove(&id),
        };
        return Err((
            ErrorCode::Internal,
            "server.json could not be written".to_owned(),
        ));
    }
    Ok(answer(&inner))
}

/// What `pr_watch.set` answers.
fn answer(inner: &Inner) -> Value {
    let watches = inner.schedules.pr_watches.values();
    json!(PrWatchList {
        watches: watches.map(|w| w.info(inner)).collect(),
        notes: Vec::new(),
    })
}

/// The checks of the commit `sha` of the watch's pull request: whether they failed. Only the
/// first [`PAGE`] check runs and statuses are read.
fn read_checks(reader: &Reader, watch: &StoredPrWatch, sha: &str) -> Result<bool, GhError> {
    let unknown = |message| GhError::Other { message };
    if !plain(sha) {
        return Err(unknown("the head commit is no commit id".to_owned()));
    }
    let commit = format!("repos/{}/commits/{sha}", watch.repo);
    let read = |what| reader.get(&watch.host, format!("{commit}/{what}?per_page={PAGE}"));
    let (runs, statuses) = (read("check-runs")?, read("status")?);
    checks_failed(&runs, &statuses)
        .map_err(|e| unknown(format!("the checks have an unknown shape: {e}")))
}

/// `pr_watch.list`: the watches and the notes nobody has acknowledged.
pub(super) fn list(shared: &Shared) -> ApiResult {
    let inner = lock(&shared.inner);
    let watches = inner.schedules.pr_watches.values();
    Ok(json!(PrWatchList {
        watches: watches.map(|w| w.info(&inner)).collect(),
        notes: inner.schedules.pr_watch_notes.list().to_vec(),
    }))
}

/// `pr_watch.ack`: removes the notes an app has shown; they stay when that cannot be written.
pub(super) fn ack(shared: &Shared, params: PrWatchAck) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let former = inner.schedules.pr_watch_notes.clone();
    if inner.schedules.pr_watch_notes.ack(params.up_to) && !shared.persist(&inner) {
        inner.schedules.pr_watch_notes = former;
        return Err((
            ErrorCode::Internal,
            "server.json could not be written".to_owned(),
        ));
    }
    Ok(json!({}))
}

impl Shared {
    /// The watch part of a sweep at `now`: drops the watches of closed spaces and starts a poll
    /// of the ones that are due on its own thread; one poll of GitHub at a time. Then types the
    /// prompts that are due.
    pub(super) fn sweep_pr_watch(self: &Arc<Self>, now: u64) {
        self.deliver_pr_watches(now);
        let asked: Vec<StoredPrWatch> = {
            let mut guard = lock(&self.inner);
            let inner = &mut *guard;
            if inner.schedules.halted {
                return;
            }
            let spaces = &inner.layout.spaces;
            let watches = &mut inner.schedules.pr_watches;
            let before = watches.len();
            watches.retain(|id, _| spaces.iter().any(|s| s.id == *id));
            if watches.len() != before {
                self.persist(inner);
            }
            let state = &mut inner.schedules;
            if state.polling {
                return;
            }
            let asked: Vec<_> = (state.pr_watches.values())
                .filter(|w| w.ended.is_none() && w.poll.due(now))
                .cloned()
                .collect();
            if asked.is_empty() {
                return;
            }
            state.polling = true;
            asked
        };
        let polling = Polling(Arc::clone(self));
        thread::spawn(move || {
            for watch in asked {
                polling.0.poll_pr_watch(watch);
            }
        });
    }

    fn poll_pr_watch(&self, asked: StoredPrWatch) {
        {
            let inner = lock(&self.inner);
            let state = &inner.schedules;
            // Shut down, switched off or replaced since the sweep: nothing is read.
            let current = state.pr_watches.get(&asked.space_id);
            if state.halted || !current.is_some_and(|w| w.same(&asked)) {
                return;
            }
        }
        let path = format!("repos/{}/pulls/{}", asked.repo, asked.number);
        let reader = self.github_reader();
        let answer = match reader.get(&asked.host, path) {
            Ok(body) => seen(&body),
            Err(GhError::NotFound) => Ok(Seen::Ended(PrWatchEnd::NotFound)),
            Err(e) => Err(e),
        };
        let (checks, review) = match &answer {
            Ok(Seen::Open { head, .. }) => (
                Some(read_checks(&reader, &asked, head)),
                Some(review::read(&reader, &asked)),
            ),
            _ => (None, None),
        };
        let failures = [
            answer.as_ref().err(),
            checks.as_ref().and_then(|c| c.as_ref().err()),
            review.as_ref().and_then(|r| r.as_ref().err()),
        ];
        for failure in failures.into_iter().flatten() {
            if let GhError::Other { message } = failure {
                self.log(
                    "pr watch",
                    &format!("{}#{}: {message}", asked.repo, asked.number),
                );
            }
        }
        let now = self.clock_ms();
        let mut inner = lock(&self.inner);
        let state = &mut inner.schedules;
        if state.halted {
            return;
        }
        let Some(watch) = state.pr_watches.get_mut(&asked.space_id) else {
            return;
        };
        // A prompt may have reached a cap while `gh` ran: that end stays.
        if !watch.same(&asked) || watch.ended.is_some() {
            return;
        }
        let former = (watch.head.clone(), watch.ended);
        let former_review = watch.review.clone();
        // A read of the review comments that failed fails the whole poll: nothing of it counts.
        let (answer, review) = match review {
            Some(Err(e)) => (Err(e), None),
            review => (answer, review.and_then(Result::ok)),
        };
        let error = match answer {
            Ok(Seen::Ended(end)) => {
                watch.ended = Some(end);
                None
            }
            Ok(Seen::Open { head, mergeable }) => {
                // A new head commit: what was remembered and what was due for it was for the
                // former. A review that is due stays.
                if watch.head.as_ref() != Some(&head) {
                    watch.head = Some(head);
                    watch.prompted.clear();
                    watch.head_prompts = 0;
                    watch.delivery.checks_failed = false;
                    watch.delivery.conflict = false;
                    watch.delivery.error = None;
                    watch.delivery.typing_failed = false;
                }
                // Not computed yet: what GitHub said before stays.
                if let Some(mergeable) = mergeable {
                    watch.delivery.conflict = !mergeable;
                }
                if let Some(review) = review {
                    watch.review.take(review);
                }
                match checks {
                    Some(Ok(failed)) => {
                        watch.delivery.checks_failed = failed;
                        None
                    }
                    // What the last read of this head said stays.
                    Some(Err(e)) => Some(e),
                    None => None,
                }
            }
            Err(e) => Some(e),
        };
        let error = error.map(|e| error_text(&watch.repo, e));
        watch.poll.done(now, error);
        let review_changed = watch.review != former_review;
        if ((watch.head.clone(), watch.ended) != former || review_changed)
            && !self.persist(&inner)
            && review_changed
        {
            // Not kept: the next poll finds the same comments new again.
            if let Some(watch) = inner.schedules.pr_watches.get_mut(&asked.space_id) {
                watch.review = former_review;
            }
        }
    }
}
