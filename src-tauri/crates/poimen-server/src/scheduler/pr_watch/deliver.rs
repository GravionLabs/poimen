//! The delivery of a due prompt of a pull request watch to the agent of the space, in every
//! sweep: the choice of the agent, its readiness, the start gate, the mark and the write. The
//! mark is stored, in one write with a note of the prompt, before anything is typed, so a prompt is typed at most once per head commit,
//! and the one about review comments once per time they became due. One prompt per sweep: of
//! several due ones the next follows once the agent is idle or done again. A prompt that reaches a cap ([`Caps`](poimen_core::pr_watch::Caps)) ends the watch in the
//! same write and is still typed.

use poimen_core::limit_gate;
use poimen_core::pr_watch::{Event, caps_in, prompt};
use poimen_protocol::{
    AgentStatus, PrWatchEnd, PrWatchEvent, PrWatchNote, Terminal, TerminalStatus,
};

use crate::agent_prompt::{draft, type_prompt};
use crate::{Inner, Shared, lock};

/// The least time before a refused start gate is asked, or a failed write of `server.json` is
/// tried, again.
const RETRY_MS: u64 = 60_000;
const NOT_WRITTEN: &str = "server.json could not be written";

/// The agent of the space: its first running terminal with a hook agent that no agent started,
/// else the first with a hook agent.
pub(super) fn agent_of<'a>(
    terminals: impl Iterator<Item = &'a Terminal>,
    space_id: &str,
) -> Option<&'a Terminal> {
    let mut started = None;
    for t in terminals {
        if t.space_id != space_id
            || t.status != TerminalStatus::Running
            || t.hook_agent_kind().is_none()
        {
            continue;
        }
        if t.started_by.is_none() {
            return Some(t);
        }
        started.get_or_insert(t);
    }
    started
}

/// Why the agent of `terminal` gets no prompt now; `unsent`: the terminal holds unsent input.
/// Unlike `agent.prompt`, an agent that reported an error gets none.
fn not_ready(terminal: &Terminal, unsent: bool) -> Option<&'static str> {
    if terminal.hibernated.is_some() {
        return Some("the agent is hibernated");
    }
    match terminal.agent.as_ref().map(|a| a.status) {
        Some(AgentStatus::Idle | AgentStatus::Done) => {}
        Some(AgentStatus::Working) => return Some("the agent is working"),
        Some(AgentStatus::Blocked) => return Some("the agent waits for an answer"),
        Some(AgentStatus::Error) => return Some("the agent reported an error"),
        None | Some(AgentStatus::Gone) => return Some("the agent has ended"),
    }
    if unsent {
        return Some("the terminal holds unsent input");
    }
    terminal
        .paused
        .is_some()
        .then_some("the agent is paused at its usage limit")
}

/// The agent that would get the due prompt now.
#[derive(PartialEq, Eq)]
struct Target {
    terminal_id: String,
    kind: String,
    account: Option<String>,
}

/// The target of the watch of the space when its prompt is due and may be typed at `now`; else
/// `None`, and the watch says why it waits.
fn target(inner: &mut Inner, space_id: &str, now: u64) -> Option<Target> {
    if inner.schedules.halted {
        return None;
    }
    let watch = inner.schedules.pr_watches.get_mut(space_id)?;
    watch.due()?;
    let found = agent_of(inner.terminals.iter().map(|t| &t.info), space_id);
    let entry = found.and_then(|found| inner.terminals.iter().find(|t| t.info.id == found.id));
    let blocked = match entry {
        None => Some("the space has no agent"),
        Some(e) if e.is_late() => Some("the agent's host has not answered yet"),
        Some(e) if e.host.is_none() => Some("the agent has ended"),
        Some(e) => not_ready(&e.info, draft(e).is_some()),
    };
    if let Some(why) = blocked {
        watch.delivery.waiting = Some(why.to_owned());
        return None;
    }
    // Further away than the wait: the clock went backwards.
    if let Some((until, why)) = &watch.delivery.hold
        && now < *until
        && *until - now <= RETRY_MS
    {
        watch.delivery.waiting.clone_from(why);
        return None;
    }
    let info = &entry?.info;
    Some(Target {
        terminal_id: info.id.clone(),
        kind: info.hook_agent_kind()?.to_owned(),
        account: info.account.clone(),
    })
}

impl Shared {
    /// Types the prompts that are due.
    pub(super) fn deliver_pr_watches(&self, now: u64) {
        let due: Vec<String> = {
            let inner = lock(&self.inner);
            let watches = inner.schedules.pr_watches.values();
            watches
                .filter(|w| w.due().is_some())
                .map(|w| w.space_id.clone())
                .collect()
        };
        for space_id in due {
            self.deliver_pr_watch(&space_id, now);
        }
    }

    fn deliver_pr_watch(&self, space_id: &str, now: u64) {
        let Some(asked) = target(&mut lock(&self.inner), space_id, now) else {
            return;
        };
        // Reads the config and the limit readings: not under `inner`.
        let argv = [asked.kind.clone()];
        let gate =
            limit_gate::start_account(&argv, asked.account.as_deref()).map(|(agent, account)| {
                let what = format!("the pull request watch of space {space_id}");
                self.start_gate(agent, &account, &what)
            });
        let caps = caps_in(self.home.as_deref());
        let mut inner = lock(&self.inner);
        // Everything may have changed meanwhile; another agent is asked at the next sweep.
        if target(&mut inner, space_id, now).as_ref() != Some(&asked) {
            return;
        }
        let Some(watch) = inner.schedules.pr_watches.get_mut(space_id) else {
            return;
        };
        if let Some(Err(reason)) = gate {
            watch.delivery.waiting = Some(reason.clone());
            watch.delivery.hold = Some((now + RETRY_MS, Some(reason)));
            return;
        }
        let Some(event) = watch.due() else {
            return;
        };
        let data = format!(
            "{}\r",
            prompt(event, &watch.host, &watch.repo, watch.number)
        );
        let former = (watch.prompted.clone(), watch.prompts, watch.head_prompts);
        if event == Event::Review {
            watch.review.due = false;
        } else {
            watch.prompted.push(event.key().to_owned());
        }
        watch.prompts += 1;
        watch.head_prompts += 1;
        // A due watch has no end yet.
        watch.ended = if watch.prompts >= caps.max_prompts {
            Some(PrWatchEnd::PromptLimit)
        } else if watch.head_prompts >= caps.max_prompts_without_commit {
            Some(PrWatchEnd::NoNewCommit)
        } else {
            None
        };
        let mut note = PrWatchNote {
            seq: 0,
            at_ms: now,
            space_id: space_id.to_owned(),
            space_name: String::new(),
            host: watch.host.clone(),
            repo: watch.repo.clone(),
            number: watch.number,
            event: match event {
                Event::Conflict => PrWatchEvent::Conflict,
                Event::Checks => PrWatchEvent::Checks,
                Event::Review => PrWatchEvent::Review,
            },
            terminal_id: asked.terminal_id.clone(),
        };
        let spaces = &inner.layout.spaces;
        if let Some(space) = spaces.iter().find(|s| s.id == space_id) {
            note.space_name.clone_from(&space.name);
        }
        let former_notes = inner.schedules.pr_watch_notes.clone();
        inner.schedules.pr_watch_notes.add(note);
        let stored = self.persist(&inner);
        if !stored {
            inner.schedules.pr_watch_notes = former_notes;
        }
        let Some(watch) = inner.schedules.pr_watches.get_mut(space_id) else {
            return;
        };
        watch.delivery.waiting = None;
        if !stored {
            (watch.prompted, watch.prompts, watch.head_prompts) = former;
            watch.ended = None;
            watch.delivery.hold = Some((now + RETRY_MS, None));
            watch.review.due |= event == Event::Review;
            watch.delivery.typing_failed = false;
            watch.delivery.error = Some(NOT_WRITTEN.to_owned());
            return;
        }
        watch.delivery.hold = None;
        watch.delivery.error = None;
        watch.delivery.typing_failed = false;
        let marked = watch.clone();
        if let Err((_, e)) = type_prompt(self, inner, &asked.terminal_id, &data) {
            let why = format!("the prompt could not be typed: {e}");
            self.log(
                "pr watch",
                &format!("{}#{}: {why}", marked.repo, marked.number),
            );
            let mut inner = lock(&self.inner);
            if let Some(watch) = inner.schedules.pr_watches.get_mut(space_id)
                && watch.same(&marked)
                && watch.head == marked.head
            {
                watch.delivery.error = Some(why);
                watch.delivery.typing_failed = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn terminal(id: &str, extra: Value) -> Terminal {
        let mut t = json!({
            "id": id, "space_id": "s1", "name": "x", "cwd": "/", "status": "running",
            "cols": 80, "rows": 24, "agent": {"status": "idle", "agent": "claude"},
        });
        for (key, value) in extra.as_object().into_iter().flatten() {
            t[key] = value.clone();
        }
        serde_json::from_value(t).unwrap()
    }

    fn status(status: &str) -> Terminal {
        terminal(
            "t1",
            json!({"agent": {"status": status, "agent": "claude"}}),
        )
    }

    #[test]
    fn only_an_idle_or_done_agent_is_ready() {
        for ready in ["idle", "done"] {
            assert_eq!(not_ready(&status(ready), false), None, "{ready}");
        }
        for (state, why) in [
            ("working", "the agent is working"),
            ("blocked", "the agent waits for an answer"),
            ("error", "the agent reported an error"),
            ("gone", "the agent has ended"),
        ] {
            assert_eq!(not_ready(&status(state), false), Some(why), "{state}");
        }
        let none = terminal("t1", json!({"agent": null}));
        assert_eq!(not_ready(&none, false), Some("the agent has ended"));
    }

    #[test]
    fn a_hibernated_a_paused_and_a_typed_in_agent_are_not_ready() {
        let hibernated = terminal(
            "t1",
            json!({"hibernated": {"agent": "claude", "session_id": "x", "since": 1}}),
        );
        assert_eq!(
            not_ready(&hibernated, false),
            Some("the agent is hibernated")
        );
        let paused = terminal("t1", json!({"paused": {"window": "five_hour"}}));
        assert_eq!(
            not_ready(&paused, false),
            Some("the agent is paused at its usage limit")
        );
        assert_eq!(
            not_ready(&status("idle"), true),
            Some("the terminal holds unsent input")
        );
    }

    #[test]
    fn the_agent_of_a_space_is_the_first_one_that_no_agent_started() {
        let of = |all: &[Terminal]| agent_of(all.iter(), "s1").map(|t| t.id.clone());
        let started = terminal("t1", json!({"started_by": "t0"}));
        let started_too = terminal("t2", json!({"started_by": "t0"}));
        let shell = terminal("t3", json!({"agent": null}));
        let exited = terminal("t4", json!({"status": "exited"}));
        let elsewhere = terminal("t5", json!({"space_id": "s2"}));
        let own = terminal("t6", json!({}));
        let later = terminal("t7", json!({}));
        let none = [shell, exited, elsewhere];
        assert_eq!(of(&none), None);
        let mut all = vec![started, started_too];
        all.extend(none);
        assert_eq!(of(&all).as_deref(), Some("t1"), "only started ones");
        all.extend([own, later]);
        assert_eq!(of(&all).as_deref(), Some("t6"));
    }
}
