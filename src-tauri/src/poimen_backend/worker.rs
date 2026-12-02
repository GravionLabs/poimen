//! What the app shows of a worker started by a lead (#1575): its model, assignment and report.

use poimen_client::protocol::Terminal;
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

/// A snapshot terminal with only the worker fields set, for `..` in `snapshot_terminal`.
pub(super) fn fields(terminal: &Terminal) -> snap::Terminal {
    snap::Terminal {
        dispatch: terminal.dispatch.clone(),
        report: terminal.report.as_ref().map(|r| snap::ReportView {
            outcome: r.outcome.clone(),
            summary: r.summary.clone(),
        }),
        model: model_arg(&terminal.args),
        ..snap::Terminal::default()
    }
}
