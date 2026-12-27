//! The questions of `agent.confirm*` and `agent.grant_*` the user has to answer in the app (#615,
//! #1211, #1601). A held call waits on a channel (`wait`); a question an MCP task polls (`open`)
//! keeps its answer and a used mark, so `take` hands the answer out once from any connection and a
//! used answer is never applied twice. Only the terminal that asked takes or withdraws it. Kept in
//! memory: a server restart forgets them (#1601, out of scope).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, Sender};

use crate::lock;

/// How long a settled question is kept, so a late poll still learns that it was used.
pub(super) const KEEP_MS: u64 = 10 * 60 * 1000;

/// The answer of a question, or that its wait ran out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Settled<A> {
    Answer(A),
    Timeout,
}

enum State<A> {
    Open,
    Answered(Settled<A>),
    Used,
    Withdrawn,
}

struct Question<C, A> {
    caller: String,
    context: C,
    /// The held call of `wait`; `None` for a question a task polls.
    waiter: Option<Sender<A>>,
    state: State<A>,
    created_ms: u64,
    due_ms: u64,
    /// When it left `Open`; 0 while open.
    settled_ms: u64,
}

/// What `take` found.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Taken<C, A> {
    /// No such question of this caller (never asked, held by a call, or dropped).
    Unknown,
    Pending {
        created_ms: u64,
        due_ms: u64,
    },
    /// The answer, handed out by this take only.
    Answered {
        settled: Settled<A>,
        context: C,
        created_ms: u64,
        due_ms: u64,
    },
    Used {
        created_ms: u64,
        due_ms: u64,
    },
    Withdrawn {
        created_ms: u64,
        due_ms: u64,
    },
}

/// What `withdraw` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Withdrawal {
    Unknown,
    /// It was open: the app still shows it.
    WithdrawnOpen,
    /// It was answered or withdrawn before; nothing applied it.
    Withdrawn,
    /// Its answer was handed out already.
    Used,
}

/// Why `answer` did not take an answer.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AnswerError<E> {
    /// Not open (unknown, settled or past its wait).
    NotFound,
    /// The answer is refused; the question stays open.
    Invalid(E),
}

/// The open and the kept questions of one kind, by id.
pub(super) struct Questions<C, A> {
    map: Mutex<HashMap<String, Question<C, A>>>,
}

impl<C, A> Default for Questions<C, A> {
    fn default() -> Self {
        Self {
            map: Mutex::new(HashMap::new()),
        }
    }
}

impl<C: Clone, A: Clone> Questions<C, A> {
    fn insert(
        &self,
        id: &str,
        caller: &str,
        context: C,
        waiter: Option<Sender<A>>,
        now: u64,
        due: u64,
    ) {
        lock(&self.map).insert(
            id.to_owned(),
            Question {
                caller: caller.to_owned(),
                context,
                waiter,
                state: State::Open,
                created_ms: now,
                due_ms: due,
                settled_ms: 0,
            },
        );
    }

    /// A question a call waits for: the answer goes to the receiver. The caller `remove`s it
    /// after its wait.
    pub(super) fn wait(
        &self,
        id: &str,
        caller: &str,
        context: C,
        now: u64,
        due: u64,
    ) -> Receiver<A> {
        let (tx, rx) = mpsc::channel();
        self.insert(id, caller, context, Some(tx), now, due);
        rx
    }

    /// A question an MCP task polls with `take`.
    pub(super) fn open(&self, id: &str, caller: &str, context: C, now: u64, due: u64) {
        self.insert(id, caller, context, None, now, due);
    }

    /// Drops the question. False when a shutdown forgot it, and so recorded it already.
    pub(super) fn remove(&self, id: &str) -> bool {
        let dropped = lock(&self.map).remove(id);
        !dropped.is_some_and(|q| q.waiter.is_some() && matches!(q.state, State::Used))
    }

    /// The user's answer, checked by `check` against the question under the lock. A held call
    /// gets it at once; a polled question keeps it until `take`. `Ok(true)`: it was a polled
    /// question (the app's dialog is settled by the caller's event).
    pub(super) fn answer<E>(
        &self,
        id: &str,
        now: u64,
        check: impl FnOnce(&C) -> Result<A, E>,
    ) -> Result<bool, AnswerError<E>> {
        let mut map = lock(&self.map);
        let Some(q) = map.get_mut(id) else {
            return Err(AnswerError::NotFound);
        };
        if !matches!(q.state, State::Open) || (q.waiter.is_none() && now >= q.due_ms) {
            return Err(AnswerError::NotFound);
        }
        let answer = check(&q.context).map_err(AnswerError::Invalid)?;
        if let Some(waiter) = q.waiter.take() {
            map.remove(id);
            let _ = waiter.send(answer);
            return Ok(false);
        }
        q.state = State::Answered(Settled::Answer(answer));
        q.settled_ms = now;
        Ok(true)
    }

    /// The answer of a polled question of `caller`, handed out once: the first take after the
    /// answer (or after the wait ran out, which answers `Timeout`) gets it and marks it used; any
    /// later take is `Used`. The bool says the wait ran out with this take (the app still shows
    /// the question).
    pub(super) fn take(&self, id: &str, caller: &str, now: u64) -> (Taken<C, A>, bool) {
        let mut map = lock(&self.map);
        let Some(q) = map
            .get_mut(id)
            .filter(|q| q.waiter.is_none() && q.caller == caller)
        else {
            return (Taken::Unknown, false);
        };
        let (created_ms, due_ms) = (q.created_ms, q.due_ms);
        let mut timed_out = false;
        if matches!(q.state, State::Open) {
            if now < q.due_ms {
                return (Taken::Pending { created_ms, due_ms }, false);
            }
            q.state = State::Answered(Settled::Timeout);
            q.settled_ms = now;
            timed_out = true;
        }
        let taken = match std::mem::replace(&mut q.state, State::Used) {
            State::Answered(settled) => Taken::Answered {
                settled,
                context: q.context.clone(),
                created_ms,
                due_ms,
            },
            State::Withdrawn => {
                q.state = State::Withdrawn;
                Taken::Withdrawn { created_ms, due_ms }
            }
            State::Used | State::Open => Taken::Used { created_ms, due_ms },
        };
        (taken, timed_out)
    }

    /// The context of the question `id`, while it is kept.
    pub(super) fn context(&self, id: &str) -> Option<C> {
        lock(&self.map).get(id).map(|q| q.context.clone())
    }

    /// Takes a polled question of `caller` back: an open or answered one is withdrawn and its
    /// answer is never handed out; that answer comes back with the result.
    pub(super) fn withdraw(&self, id: &str, caller: &str, now: u64) -> (Withdrawal, Option<A>) {
        let mut map = lock(&self.map);
        let Some(q) = map
            .get_mut(id)
            .filter(|q| q.waiter.is_none() && q.caller == caller)
        else {
            return (Withdrawal::Unknown, None);
        };
        let unused = match &q.state {
            State::Answered(Settled::Answer(a)) => Some(a.clone()),
            _ => None,
        };
        let found = match q.state {
            State::Used => Withdrawal::Used,
            State::Withdrawn => Withdrawal::Withdrawn,
            State::Open => {
                q.state = State::Withdrawn;
                q.settled_ms = now;
                Withdrawal::WithdrawnOpen
            }
            State::Answered(_) => {
                q.state = State::Withdrawn;
                Withdrawal::Withdrawn
            }
        };
        (found, unused)
    }

    /// Settles the polled questions whose wait ran out as `Timeout` (their ids are returned, the
    /// app still shows them) and drops those settled more than [`KEEP_MS`] ago; the answers
    /// nobody took of the dropped ones come back with their context.
    pub(super) fn sweep(&self, now: u64) -> (Vec<String>, Vec<(C, A)>) {
        let mut map = lock(&self.map);
        let mut timed_out = Vec::new();
        for (id, q) in map.iter_mut() {
            if q.waiter.is_none() && matches!(q.state, State::Open) && now >= q.due_ms {
                q.state = State::Answered(Settled::Timeout);
                q.settled_ms = now;
                timed_out.push(id.clone());
            }
        }
        let mut unused = Vec::new();
        map.retain(|_, q| {
            let keep = q.waiter.is_some()
                || matches!(q.state, State::Open)
                || q.settled_ms.saturating_add(KEEP_MS) > now;
            if !keep && let State::Answered(Settled::Answer(a)) = &q.state {
                unused.push((q.context.clone(), a.clone()));
            }
            keep
        });
        (timed_out, unused)
    }

    /// Ends what the shutdown of the server forgets: every open question (`None`) and every
    /// answer nobody took yet, each once. No answer is taken for them any more; a held call keeps
    /// its sender, so it is not woken.
    pub(super) fn forget(&self) -> Vec<(C, Option<A>)> {
        let mut forgotten = Vec::new();
        for q in lock(&self.map).values_mut() {
            let answer = match &q.state {
                State::Open => None,
                State::Answered(Settled::Answer(a)) => Some(a.clone()),
                _ => continue,
            };
            forgotten.push((q.context.clone(), answer));
            q.state = State::Used;
        }
        forgotten
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Q = Questions<&'static str, bool>;

    #[test]
    fn an_answer_is_kept_until_it_is_taken_and_handed_out_once() {
        let q = Q::default();
        q.open("c1", "lead", "ctx", 100, 1100);
        assert_eq!(
            q.take("c1", "lead", 200).0,
            Taken::Pending {
                created_ms: 100,
                due_ms: 1100
            }
        );
        assert_eq!(q.answer::<()>("c1", 300, |_| Ok(true)), Ok(true));
        // The answer outlives its wait: it is kept until taken.
        let (taken, timed_out) = q.take("c1", "lead", 5000);
        assert!(!timed_out);
        assert_eq!(
            taken,
            Taken::Answered {
                settled: Settled::Answer(true),
                context: "ctx",
                created_ms: 100,
                due_ms: 1100
            }
        );
        // A second take never hands out the same answer again.
        assert!(matches!(q.take("c1", "lead", 5001).0, Taken::Used { .. }));
        // A second answer is refused.
        assert_eq!(
            q.answer::<()>("c1", 5002, |_| Ok(false)),
            Err(AnswerError::NotFound)
        );
    }

    #[test]
    fn a_question_past_its_wait_is_a_timeout_once() {
        let q = Q::default();
        q.open("c1", "lead", "ctx", 100, 200);
        // Too late to answer.
        assert_eq!(
            q.answer::<()>("c1", 200, |_| Ok(true)),
            Err(AnswerError::NotFound)
        );
        let (taken, timed_out) = q.take("c1", "lead", 250);
        assert!(timed_out);
        assert!(matches!(
            taken,
            Taken::Answered {
                settled: Settled::Timeout,
                ..
            }
        ));
        assert!(matches!(q.take("c1", "lead", 260).0, Taken::Used { .. }));
    }

    #[test]
    fn the_sweep_times_out_open_questions_and_drops_old_ones() {
        let q = Q::default();
        q.open("c1", "lead", "ctx", 100, 200);
        q.open("c2", "lead", "ctx", 100, 10_000);
        assert_eq!(q.sweep(250).0, vec!["c1".to_string()]);
        // Settled by the sweep: the take hands out the timeout, and says nothing timed out now.
        let (taken, timed_out) = q.take("c1", "lead", 300);
        assert!(!timed_out);
        assert!(matches!(
            taken,
            Taken::Answered {
                settled: Settled::Timeout,
                ..
            }
        ));
        assert!(q.sweep(250 + KEEP_MS).0.contains(&"c2".to_string()));
        assert_eq!(q.take("c1", "lead", 250 + KEEP_MS).0, Taken::Unknown);
    }

    #[test]
    fn only_the_asker_takes_or_withdraws() {
        let q = Q::default();
        q.open("c1", "lead", "ctx", 100, 1000);
        q.answer::<()>("c1", 150, |_| Ok(true)).unwrap();
        assert_eq!(q.take("c1", "other", 200).0, Taken::Unknown);
        assert_eq!(q.withdraw("c1", "other", 200).0, Withdrawal::Unknown);
        assert!(matches!(
            q.take("c1", "lead", 200).0,
            Taken::Answered { .. }
        ));
    }

    #[test]
    fn a_withdrawn_question_hands_out_no_answer() {
        let q = Q::default();
        q.open("c1", "lead", "ctx", 100, 1000);
        assert_eq!(q.withdraw("c1", "lead", 150).0, Withdrawal::WithdrawnOpen);
        assert_eq!(
            q.answer::<()>("c1", 160, |_| Ok(true)),
            Err(AnswerError::NotFound)
        );
        assert!(matches!(
            q.take("c1", "lead", 170).0,
            Taken::Withdrawn { .. }
        ));
        assert!(matches!(
            q.take("c1", "lead", 171).0,
            Taken::Withdrawn { .. }
        ));
        // An answered question that was not taken yet is withdrawn without applying it.
        q.open("c2", "lead", "ctx", 100, 1000);
        q.answer::<()>("c2", 150, |_| Ok(true)).unwrap();
        assert_eq!(q.withdraw("c2", "lead", 160).0, Withdrawal::Withdrawn);
        assert!(matches!(
            q.take("c2", "lead", 170).0,
            Taken::Withdrawn { .. }
        ));
        // A used one stays used.
        q.open("c3", "lead", "ctx", 100, 1000);
        q.answer::<()>("c3", 150, |_| Ok(true)).unwrap();
        q.take("c3", "lead", 160);
        assert_eq!(q.withdraw("c3", "lead", 170).0, Withdrawal::Used);
    }

    #[test]
    fn a_held_call_gets_the_answer_and_is_never_taken() {
        let q = Q::default();
        let rx = q.wait("c1", "lead", "ctx", 100, 1000);
        assert_eq!(q.take("c1", "lead", 150).0, Taken::Unknown);
        assert_eq!(q.answer::<()>("c1", 160, |_| Ok(true)), Ok(false));
        assert!(rx.recv().unwrap());
        assert_eq!(
            q.answer::<()>("c1", 170, |_| Ok(true)),
            Err(AnswerError::NotFound)
        );
    }

    #[test]
    fn a_forgotten_question_is_reported_once_and_takes_no_answer() {
        let q = Q::default();
        let rx = q.wait("held", "lead", "h", 100, 1000);
        q.open("polled", "lead", "p", 100, 1000);
        q.answer::<()>("polled", 150, |_| Ok(true)).unwrap();
        let mut forgotten = q.forget();
        forgotten.sort();
        assert_eq!(forgotten, [("h", None), ("p", Some(true))]);
        assert!(q.forget().is_empty());
        assert_eq!(
            q.answer::<()>("held", 160, |_| Ok(true)),
            Err(AnswerError::NotFound)
        );
        // The held call is not woken, and learns that its question was recorded.
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert!(!q.remove("held"));
        assert!(q.remove("unknown"));
    }

    #[test]
    fn a_refused_answer_leaves_the_question_open() {
        let q = Q::default();
        q.open("c1", "lead", "ctx", 100, 1000);
        assert_eq!(
            q.answer("c1", 150, |_| Err("too wide")),
            Err(AnswerError::Invalid("too wide"))
        );
        assert_eq!(q.answer::<()>("c1", 160, |_| Ok(false)), Ok(true));
        assert!(matches!(
            q.take("c1", "lead", 170).0,
            Taken::Answered {
                settled: Settled::Answer(false),
                ..
            }
        ));
    }
}
