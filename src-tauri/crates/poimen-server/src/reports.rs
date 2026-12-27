//! `terminal.report_done` (#980): the agent of a terminal reports its result once at its end. Each
//! assignment of a terminal has a dispatch id (`terminal.dispatch`, #1347); only a report on the
//! latest one is accepted, once (and once more while its verify is `returned`). The
//! server stores it on the terminal (`Terminal.report`, kept in `server.json`) and tells the agent
//! that started the terminal (`Terminal.started_by`) with one line typed into it. The line names
//! the reporting terminal and the outcome, never the summary (the starter reads that with
//! `wait_agent`/`read_agent`). While the starter works or waits for the user the line waits; the
//! sweeper types it once the starter is idle or done. While the verify of the report is pending no
//! line is typed; afterwards the line also names its result. A starter that is gone or has no agent is
//! not told. A report the starter already read (`terminal.report_read`, #1574) is `notified`: its
//! line is never typed.
//!
//! A `succeeded` report also starts the project's `verify` (`verify.rs`), which `terminal.verify`
//! starts on demand.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use poimen_protocol::report::{
    AgentReport, DispatchResult, TerminalDispatch, TerminalReportDone, TerminalReportRead,
};
use poimen_protocol::verify::{Verify, VerifyStatus};
use poimen_protocol::{AgentStatus, TerminalStatus};
use serde_json::json;

use crate::{ApiResult, Request, Shared, invalid, lock, now_millis, parsed, terminal_mut};

#[path = "verify.rs"]
mod verify;
use verify::Origin;
pub(crate) use verify::VerifyOrphans;

/// How often a waiting line is tried again.
const SWEEP: Duration = Duration::from_secs(1);

const OUTCOMES: [&str; 3] = ["succeeded", "failed", "cancelled"];
const MAX_SUMMARY: usize = 4000;
const MAX_FILES: usize = 100;
const MAX_FILE: usize = 500;

/// The requests about the dispatch of a terminal, its report and the verify of its project.
pub(crate) const METHODS: [&str; 4] = [
    "terminal.dispatch",
    "terminal.report_read",
    "terminal.report_done",
    "terminal.verify",
];

/// Handles one of [`METHODS`].
pub(crate) fn dispatch(method: &str, shared: &Arc<Shared>, request: &Request) -> ApiResult {
    match method {
        "terminal.dispatch" => terminal_dispatch(shared, parsed(request)?),
        "terminal.report_done" => terminal_report_done(shared, parsed(request)?),
        "terminal.verify" => verify::terminal_verify(shared, parsed(request)?),
        _ => terminal_report_read(shared, parsed(request)?),
    }
}

/// A new dispatch id for the terminal, which makes every earlier one stale. The time keeps it
/// apart from the ids of an earlier server run, the counter from those of the same millisecond.
fn terminal_dispatch(shared: &Shared, p: TerminalDispatch) -> ApiResult {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    if entry.info.status == TerminalStatus::Exited {
        return Err(invalid("the terminal has ended"));
    }
    let dispatch = format!("d{}-{}", now_millis(), NEXT.fetch_add(1, Ordering::Relaxed));
    entry.info.dispatch = Some(dispatch.clone());
    shared.persist(&inner);
    Ok(json!(DispatchResult { dispatch }))
}

pub(crate) fn terminal_report_done(shared: &Arc<Shared>, p: TerminalReportDone) -> ApiResult {
    if !OUTCOMES.contains(&p.outcome.as_str()) {
        return Err(invalid("outcome must be succeeded, failed or cancelled"));
    }
    let summary = p.summary.trim();
    if summary.is_empty() || summary.chars().count() > MAX_SUMMARY {
        return Err(invalid(format!(
            "summary must be 1 to {MAX_SUMMARY} characters"
        )));
    }
    if p.files.len() > MAX_FILES || p.files.iter().any(|f| f.chars().count() > MAX_FILE) {
        return Err(invalid(format!(
            "at most {MAX_FILES} files of at most {MAX_FILE} characters"
        )));
    }
    // Decided before the lock: it asks git.
    let planned = (p.outcome == "succeeded")
        .then(|| shared.plan_verify(&p.terminal_id).ok())
        .flatten();
    let (report, verify) = {
        let mut inner = lock(&shared.inner);
        let entry = terminal_mut(&mut inner, &p.terminal_id)?;
        if entry.info.status == TerminalStatus::Exited {
            return Err(invalid("the terminal has ended"));
        }
        let latest = entry.info.dispatch.clone();
        if let Some(given) = &p.dispatch
            && latest.as_ref() != Some(given)
        {
            let current = latest.as_deref().unwrap_or("none");
            return Err(invalid(format!(
                "stale dispatch {}; the current dispatch of this terminal is {current}",
                plain(given)
            )));
        }
        // Without `dispatch` (one more release) the report counts for the latest one.
        // A `returned` verify asks for one more report on its dispatch.
        let asked_again = entry
            .info
            .verify
            .as_ref()
            .is_some_and(|v| v.status == VerifyStatus::Returned && v.dispatch == latest);
        if !asked_again
            && entry
                .info
                .report
                .as_ref()
                .is_some_and(|r| r.dispatch == latest)
        {
            return Err(invalid("the terminal has already reported; report once"));
        }
        let report = AgentReport {
            outcome: p.outcome,
            summary: summary.to_owned(),
            files: p.files,
            at: now_millis(),
            // Nobody started this terminal: nobody to tell.
            notified: entry.info.started_by.is_none(),
            dispatch: latest,
        };
        entry.info.report = Some(report.clone());
        if planned.is_none() {
            shared.fail_return(&mut inner, &p.terminal_id);
        }
        // Under the same hold: no list shows this report without its verify.
        let verify = planned.and_then(|plan| {
            let origin = Origin::Report(&report);
            shared.begin_verify(&mut inner, &p.terminal_id, plan, origin)
        });
        shared.persist(&inner);
        (report, verify)
    };
    shared.deliver_reports();
    if let Some(verify) = verify {
        // A start that fails is stored on the verify and logged; the report stands.
        let _ = shared.start_verify(verify);
    }
    Ok(json!(report))
}

/// The starter read the report (`wait_agent`, `wait_any`, `read_agent`): its line is never typed.
/// Answers `{marked}`: whether a report on the asked dispatch (default: the latest) is stored.
fn terminal_report_read(shared: &Shared, p: TerminalReportRead) -> ApiResult {
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    let wanted = p.dispatch.or_else(|| entry.info.dispatch.clone());
    let marked = match entry.info.report.as_mut() {
        Some(report) if report.dispatch == wanted => {
            if !report.notified {
                report.notified = true;
                shared.persist(&inner);
            }
            true
        }
        _ => false,
    };
    Ok(json!({ "marked": marked }))
}

/// What the line says about the verify of the report, once its result is there.
fn verify_note(verify: &Verify) -> String {
    match (verify.status, verify.exit_code) {
        (VerifyStatus::Passed, _) => ", verify passed".into(),
        (VerifyStatus::Failed, Some(code)) => format!(", verify failed (exit {code})"),
        (VerifyStatus::Failed, None) => ", verify failed".into(),
        (VerifyStatus::TimedOut, _) => ", verify timed out".into(),
        (VerifyStatus::Running | VerifyStatus::Returned, _) => String::new(),
    }
}

/// One line without control characters, so a terminal name cannot type a second command.
fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

impl Shared {
    /// Types the line of every report whose starter is idle or done; marks the reports of a
    /// starter that cannot be told. Called after a report and by the sweeper.
    pub(crate) fn deliver_reports(&self) {
        let mut typing = Vec::new();
        let mut changed = false;
        {
            let mut inner = lock(&self.inner);
            let waiting: Vec<(usize, String, String)> = inner
                .terminals
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    let report = t.info.report.as_ref().filter(|r| !r.notified)?;
                    let starter = t.info.started_by.clone()?;
                    let verify = t.info.verify.as_ref();
                    let verify = verify.filter(|v| v.dispatch == report.dispatch);
                    if verify.is_some_and(Verify::pending) {
                        return None;
                    }
                    let line = format!(
                        "poimen: terminal {} ({}) reported {}{}. Read it with wait_agent or read_agent.",
                        t.info.id,
                        plain(&t.info.name),
                        report.outcome,
                        verify.map(verify_note).unwrap_or_default()
                    );
                    Some((i, starter, line))
                })
                .collect();
            for (i, starter, line) in waiting {
                let target = inner.terminals.iter().find(|t| t.info.id == starter);
                let tell = match target {
                    None => None,
                    Some(t) if t.info.status == TerminalStatus::Exited => None,
                    // A hibernated agent is a bare shell: the line waits for the resume.
                    Some(t) if t.info.hibernated.is_some() => continue,
                    // Its host has not answered yet: the line waits.
                    Some(t) if t.is_late() => continue,
                    Some(t) => match t.info.agent.as_ref().map(|a| a.status) {
                        None | Some(AgentStatus::Gone) => None,
                        Some(AgentStatus::Idle | AgentStatus::Done) => {
                            Some(t.host.as_ref().map(|h| h.writer()))
                        }
                        // Working, blocked or in error: the line waits.
                        Some(_) => continue,
                    },
                };
                if let Some(report) = inner.terminals[i].info.report.as_mut() {
                    report.notified = true;
                    changed = true;
                }
                if let Some(Some(writer)) = tell {
                    typing.push((writer, format!("{line}\r")));
                }
            }
            if !changed {
                return;
            }
            self.persist(&inner);
        }
        for (writer, text) in typing {
            if let Err(e) = writer.write(text.as_bytes()) {
                self.log("report", &format!("the report line was not typed: {e}"));
            }
        }
    }
}

/// Runs [`Shared::deliver_reports`], drops ended grants (ADR 0018), times out the questions
/// MCP tasks poll (#1601) and sweeps the verifies on a timer for the life of the server.
pub(crate) fn spawn_sweeper(shared: &std::sync::Arc<Shared>) {
    let shared = std::sync::Arc::clone(shared);
    thread::spawn(move || {
        loop {
            thread::sleep(SWEEP);
            shared.deliver_reports();
            shared.prune_grants();
            shared.sweep_questions();
            shared.verify_sweep(now_millis());
        }
    });
}
