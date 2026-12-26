//! What the app shows of a worker started by a lead (#1575): its model, assignment, report and verify.

use poimen_client::protocol::Terminal;
use poimen_client::protocol::verify::{Verify, VerifyStatus};
use poimen_core::snapshot as snap;

/// The model named on an agent's command line: `--model <name>` or `--model=<name>`.
fn model_arg(args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == "--model" {
            return it.next().filter(|m| !m.is_empty()).cloned();
        }
        if let Some(m) = arg.strip_prefix("--model=") {
            return (!m.is_empty()).then(|| m.to_owned());
        }
    }
    None
}

fn verify_view(verify: &Verify) -> snap::VerifyView {
    let status = match verify.status {
        VerifyStatus::Running => "running",
        VerifyStatus::Passed => "passed",
        VerifyStatus::Failed => "failed",
        VerifyStatus::TimedOut => "timed_out",
        VerifyStatus::Returned => "returned",
    };
    snap::VerifyView {
        status: status.to_owned(),
        exit_code: verify.exit_code,
    }
}

/// A snapshot terminal with only the worker fields set, for `..` in `snapshot_terminal`.
pub(super) fn fields(terminal: &Terminal) -> snap::Terminal {
    snap::Terminal {
        dispatch: terminal.dispatch.clone(),
        report: terminal.report.as_ref().map(|r| snap::ReportView {
            outcome: r.outcome.clone(),
            summary: r.summary.clone(),
        }),
        // A verify of an earlier dispatch says nothing about the current work.
        verify: terminal
            .verify
            .as_ref()
            .filter(|v| v.dispatch.is_none() || v.dispatch == terminal.dispatch)
            .map(verify_view),
        model: model_arg(&terminal.args),
        ..snap::Terminal::default()
    }
}
