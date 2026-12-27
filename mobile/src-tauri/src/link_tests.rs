//! The reconnect loop on tokio's mocked clock: time only moves when every task waits, so the
//! delays are exact and nothing waits in real time.

use std::collections::VecDeque;
use std::future::pending;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use super::*;

const S: Duration = Duration::from_secs(1);

fn timing() -> Timing {
    Timing {
        first_retry: S,
        max_retry: 8 * S,
        heartbeat: 15 * S,
        heartbeat_timeout: 45 * S,
    }
}

/// How a scripted connection behaves once made.
#[derive(Clone, Copy)]
enum Script {
    /// The dial fails.
    Fail,
    /// The machine closes the session before its first answer.
    Unanswered,
    /// The connection ends at once.
    EndAtOnce,
    /// The machine never sends anything: a half-open connection.
    Silent,
    /// The machine sends one list, then nothing.
    OneList,
    /// The machine sends one list that makes another one due, then nothing; asking it takes
    /// longer than the heartbeat's interval.
    SlowAsk,
    /// One session answers every 5 s; the other one went half-open: silent from the start.
    HalfOpen,
}

/// What the loop did, with the mocked time of each step.
#[derive(Default)]
struct Log {
    dials: Vec<Instant>,
    pings: Vec<Instant>,
    asked: Vec<Instant>,
    /// The method of every call a connection sent.
    called: Vec<&'static str>,
}

struct FakeDial {
    script: VecDeque<Script>,
    log: Arc<Mutex<Log>>,
    dialed: mpsc::UnboundedSender<()>,
}

struct FakeConn {
    script: Script,
    log: Arc<Mutex<Log>>,
    due: bool,
    last_heard: Instant,
}

impl Dial for FakeDial {
    type Conn = FakeConn;

    async fn dial(&mut self) -> Result<(FakeConn, ServerInfo), LinkError> {
        self.log.lock().unwrap().dials.push(Instant::now());
        let _ = self.dialed.send(());
        let script = self.script.pop_front().unwrap_or(Script::Fail);
        match script {
            Script::Fail => return Err(LinkError::Refused("unknown machine".into())),
            Script::Unanswered => return Err(LinkError::Unanswered),
            _ => {}
        }
        let conn = FakeConn {
            script,
            log: self.log.clone(),
            due: false,
            last_heard: Instant::now(),
        };
        let info = ServerInfo {
            version: "0.68.3".into(),
            protocol: 1,
        };
        Ok((conn, info))
    }
}

impl Conn for FakeConn {
    async fn heard(&mut self) -> Result<Option<Data>, LinkError> {
        match self.script {
            Script::EndAtOnce => Err(LinkError::Closed),
            Script::OneList => {
                self.script = Script::Silent;
                self.last_heard = Instant::now();
                Ok(Some(spaces()))
            }
            Script::SlowAsk => {
                self.script = Script::Silent;
                self.last_heard = Instant::now();
                self.due = true;
                Ok(Some(spaces()))
            }
            // The quiet session keeps `last_heard` at the start.
            Script::HalfOpen => {
                sleep(5 * S).await;
                Ok(None)
            }
            _ => pending().await,
        }
    }

    async fn flush(&mut self) -> Result<(), LinkError> {
        if std::mem::take(&mut self.due) {
            sleep(20 * S).await;
            self.log.lock().unwrap().asked.push(Instant::now());
        }
        Ok(())
    }

    async fn call(&mut self, call: Call) -> Result<(), LinkError> {
        self.log.lock().unwrap().called.push(call.method);
        let _ = call.reply.send(Ok(json!({ "sent": true })));
        Ok(())
    }

    async fn ping(&mut self) -> Result<(), LinkError> {
        self.log.lock().unwrap().pings.push(Instant::now());
        Ok(())
    }

    fn last_heard(&self) -> Instant {
        self.last_heard
    }
}

/// Runs the loop over `script` until it dialed `dials` times; the log and every report.
async fn run(script: &[Script], dials: usize) -> (Log, Vec<Report>) {
    let log = Arc::new(Mutex::new(Log::default()));
    let reports = Arc::new(Mutex::new(Vec::new()));
    let (dialed, mut dialed_rx) = mpsc::unbounded_channel();
    let dial = FakeDial {
        script: script.iter().copied().collect(),
        log: log.clone(),
        dialed,
    };
    let seen = reports.clone();
    let (_calls, calls_rx) = mpsc::unbounded_channel();
    let task = tokio::spawn(supervise(dial, timing(), calls_rx, move |r| {
        seen.lock().unwrap().push(r)
    }));
    for _ in 0..dials {
        dialed_rx.recv().await.unwrap();
    }
    task.abort();
    let _ = task.await;
    let log = std::mem::take(&mut *log.lock().unwrap());
    let reports = std::mem::take(&mut *reports.lock().unwrap());
    (log, reports)
}

/// The gaps between consecutive times, in whole seconds.
fn gaps(times: &[Instant]) -> Vec<u64> {
    times.windows(2).map(|w| (w[1] - w[0]).as_secs()).collect()
}

#[tokio::test(start_paused = true)]
async fn failed_dials_back_off_doubling_up_to_the_cap_and_never_give_up() {
    let (log, reports) = run(&[], 7).await;
    assert_eq!(gaps(&log.dials), [1, 2, 4, 8, 8, 8]);
    assert_eq!(
        reports[..2],
        [
            Report::Status(Status::Connecting),
            Report::Status(Status::Waiting {
                error: "the relay refused: unknown machine".into(),
                retry_in_ms: 1000,
            }),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_made_connection_resets_the_backoff() {
    use Script::*;
    let (log, reports) = run(&[Fail, Fail, Fail, EndAtOnce, Fail], 6).await;
    // 1, 2 and 4 s after the failures; the connection ends at once, and the waits start at 1 s again.
    assert_eq!(gaps(&log.dials), [1, 2, 4, 1, 2]);
    assert!(reports.contains(&Report::Status(Status::Connected {
        version: "0.68.3".into()
    })));
    assert!(reports.contains(&Report::Status(Status::Waiting {
        error: "the connection ended".into(),
        retry_in_ms: 1000,
    })));
}

#[tokio::test(start_paused = true)]
async fn a_silent_connection_is_pinged_and_then_closed_by_the_heartbeat() {
    let (log, reports) = run(&[Script::Silent], 2).await;
    let connected = log.dials[0];
    let pinged: Vec<u64> = log
        .pings
        .iter()
        .map(|t| (*t - connected).as_secs())
        .collect();
    assert_eq!(pinged, [15, 30]);
    // Closed at 45 s, dialed again after the first delay.
    assert_eq!((log.dials[1] - connected).as_secs(), 46);
    assert!(reports.contains(&Report::Status(Status::Waiting {
        error: "the connection timed out".into(),
        retry_in_ms: 1000,
    })));
}

#[tokio::test(start_paused = true)]
async fn a_list_made_due_is_asked_outside_the_heartbeat_even_when_asking_outlasts_its_interval() {
    let (log, _) = run(&[Script::SlowAsk], 2).await;
    let connected = log.dials[0];
    let asked: Vec<u64> = log
        .asked
        .iter()
        .map(|t| (*t - connected).as_secs())
        .collect();
    // Sent whole after 20 s, though the heartbeat was due at 15 s.
    assert_eq!(asked, [20]);
}

#[tokio::test(start_paused = true)]
async fn a_half_open_session_ends_the_connection_though_the_other_one_answers() {
    let (log, reports) = timeout(600 * S, run(&[Script::HalfOpen], 2))
        .await
        .expect("the half-open session was never noticed");
    let connected = log.dials[0];
    let pinged: Vec<u64> = log
        .pings
        .iter()
        .map(|t| (*t - connected).as_secs())
        .collect();
    assert_eq!(pinged, [15, 30]);
    assert_eq!((log.dials[1] - connected).as_secs(), 46);
    assert!(reports.contains(&Report::Status(Status::Waiting {
        error: "the connection timed out".into(),
        retry_in_ms: 1000,
    })));
}

/// Starts the loop over `script` with a call channel; the log, the sender and the task.
fn start_with_calls(
    script: &[Script],
) -> (
    Arc<Mutex<Log>>,
    mpsc::UnboundedSender<Call>,
    mpsc::UnboundedReceiver<()>,
    tokio::task::JoinHandle<()>,
) {
    let log = Arc::new(Mutex::new(Log::default()));
    let (dialed, dialed_rx) = mpsc::unbounded_channel();
    let dial = FakeDial {
        script: script.iter().copied().collect(),
        log: log.clone(),
        dialed,
    };
    let (calls, calls_rx) = mpsc::unbounded_channel();
    let task = tokio::spawn(supervise(dial, timing(), calls_rx, |_| {}));
    (log, calls, dialed_rx, task)
}

/// Sends a prompt call; its reply.
async fn prompt(calls: &mpsc::UnboundedSender<Call>) -> crate::machine_conn::CallReply {
    let (reply, answer) = tokio::sync::oneshot::channel();
    calls
        .send(Call {
            method: "agent.prompt",
            params: json!({ "terminal_id": "t1", "text": "go on" }),
            reply,
        })
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), answer)
        .await
        .expect("the call got no answer: the loop never took it")
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_call_goes_to_the_open_connection_and_gets_its_answer() {
    let (log, calls, mut dialed, task) = start_with_calls(&[Script::Silent]);
    dialed.recv().await.unwrap();
    assert_eq!(prompt(&calls).await, Ok(json!({ "sent": true })));
    assert_eq!(log.lock().unwrap().called, ["agent.prompt"]);
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_call_without_a_connection_is_refused_at_once_and_never_sent_later() {
    let (log, calls, mut dialed, task) = start_with_calls(&[Script::Fail, Script::Silent]);
    dialed.recv().await.unwrap();
    let asked = Instant::now();
    // The first dial failed: the loop waits 1 s before the next one.
    let reply = prompt(&calls).await;
    assert_eq!(
        reply,
        Err(CallError::new(
            "not_connected",
            "the machine is not connected"
        ))
    );
    assert!(
        Instant::now() - asked < S,
        "refused without waiting for the dial"
    );
    dialed.recv().await.unwrap();
    sleep(S).await;
    assert!(
        log.lock().unwrap().called.is_empty(),
        "kept for the next connection"
    );
    task.abort();
}

fn spaces() -> Data {
    Data::Answer {
        method: "space.list".into(),
        result: json!({ "spaces": [], "tabs": [] }),
    }
}

#[tokio::test(start_paused = true)]
async fn what_the_machine_sends_for_the_views_is_reported_after_it_was_seen() {
    let (_, reports) = run(&[Script::OneList], 2).await;
    let connected = reports
        .iter()
        .position(|r| matches!(r, Report::Status(Status::Connected { .. })))
        .unwrap();
    assert_eq!(
        reports[connected + 1..connected + 3],
        [Report::Seen, Report::Data(spaces())]
    );
}

#[tokio::test(start_paused = true)]
async fn a_made_connection_is_seen_before_it_is_reported_connected() {
    // `Connected` is the change the views read: the time it was reached must be there already.
    let (_, reports) = run(&[Script::Silent], 2).await;
    assert_eq!(
        reports[..3],
        [
            Report::Status(Status::Connecting),
            Report::Seen,
            Report::Status(Status::Connected {
                version: "0.68.3".into()
            }),
        ]
    );
}

/// The states reported, without the lists and the signs of life.
fn states(reports: &[Report]) -> Vec<&'static str> {
    reports
        .iter()
        .filter_map(|r| match r {
            Report::Status(Status::Connecting) => Some("connecting"),
            Report::Status(Status::Connected { .. }) => Some("connected"),
            Report::Status(Status::Waiting { .. }) => Some("waiting"),
            Report::Status(Status::NotAccepted) => Some("notAccepted"),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn three_unanswered_attempts_show_the_refusal_until_a_session_is_accepted() {
    use Script::*;
    let script = [Unanswered, Unanswered, Unanswered, Unanswered, EndAtOnce];
    let (log, reports) = run(&script, 6).await;
    // Still asked again with the backoff.
    assert_eq!(gaps(&log.dials), [1, 2, 4, 8, 1]);
    assert_eq!(
        states(&reports)[..10],
        [
            "connecting",
            "waiting",
            "connecting",
            "waiting",
            "connecting",
            "notAccepted",
            // No `connecting` in between: the status stays.
            "notAccepted",
            "connected",
            "waiting",
            "connecting",
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn any_other_result_starts_the_count_of_unanswered_attempts_again() {
    use Script::*;
    let script = [Unanswered, Unanswered, Fail, Unanswered, Unanswered];
    let (_, reports) = run(&script, 6).await;
    assert!(!states(&reports).contains(&"notAccepted"), "{reports:?}");

    // Also once the refusal shows: a machine that is away is not one that refuses.
    let script = [Unanswered, Unanswered, Unanswered, Fail, Unanswered];
    let (_, reports) = run(&script, 6).await;
    let states = states(&reports);
    let refused = states.iter().position(|s| *s == "notAccepted").unwrap();
    assert_eq!(
        states[refused + 1..refused + 4],
        ["waiting", "connecting", "waiting"]
    );
}

#[test]
fn a_status_serializes_with_its_state_tag() {
    let connected = Status::Connected {
        version: "1.2.3".into(),
    };
    assert_eq!(
        serde_json::to_value(&connected).unwrap(),
        json!({ "state": "connected", "version": "1.2.3" })
    );
    let waiting = Status::Waiting {
        error: "x".into(),
        retry_in_ms: 5,
    };
    assert_eq!(
        serde_json::to_value(&waiting).unwrap(),
        json!({ "state": "waiting", "error": "x", "retryInMs": 5 })
    );
    assert_eq!(
        serde_json::to_value(Status::NotAccepted).unwrap(),
        json!({ "state": "notAccepted" })
    );
}
