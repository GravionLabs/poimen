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
    /// The connection ends at once.
    EndAtOnce,
    /// The machine never sends anything: a half-open connection.
    Silent,
    /// The machine sends one list, then nothing.
    OneList,
}

/// What the loop did, with the mocked time of each step.
#[derive(Default)]
struct Log {
    dials: Vec<Instant>,
    pings: Vec<Instant>,
}

struct FakeDial {
    script: VecDeque<Script>,
    log: Arc<Mutex<Log>>,
    dialed: mpsc::UnboundedSender<()>,
}

struct FakeConn {
    script: Script,
    log: Arc<Mutex<Log>>,
}

impl Dial for FakeDial {
    type Conn = FakeConn;

    async fn dial(&mut self) -> Result<(FakeConn, ServerInfo), LinkError> {
        self.log.lock().unwrap().dials.push(Instant::now());
        let _ = self.dialed.send(());
        let script = self.script.pop_front().unwrap_or(Script::Fail);
        if let Script::Fail = script {
            return Err(LinkError::Refused("unknown machine".into()));
        }
        let conn = FakeConn {
            script,
            log: self.log.clone(),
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
                Ok(Some(spaces()))
            }
            _ => pending().await,
        }
    }

    async fn ping(&mut self) -> Result<(), LinkError> {
        self.log.lock().unwrap().pings.push(Instant::now());
        Ok(())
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
    let task = tokio::spawn(supervise(dial, timing(), move |r| {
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
        reports[connected + 1..connected + 4],
        [Report::Seen, Report::Seen, Report::Data(spaces())]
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
}
