//! What poimen adds to a gh-aw workflow run locally (ADR 0038, #1888). The library
//! (`agent-scripts`) reads and maps the file; this module holds only the host's own rules: the
//! notices of a local run and why a run without an issue or a pull request does not start.

/// Said of every local gh-aw run (ADR 0038, "What a local run does not reproduce").
pub const LOCAL_RUN: &str =
    "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows";

/// Said of a workflow with `safe-outputs` until the preview of safe outputs exists (#1889).
pub const SAFE_OUTPUTS_NOT_COLLECTED: &str = "safe-outputs: not collected yet; the run gets no safe-output tools and writes nothing to GitHub";

/// Why a run of a workflow that reads the issue or pull request does not start.
pub const NEEDS_EVENT: &str = "reads ${{ github.* }} and runs only on an issue or pull request";

/// The notices poimen shows with a gh-aw workflow, after the library's warnings.
pub fn notices(warnings: impl IntoIterator<Item = String>, safe_outputs: bool) -> Vec<String> {
    let mut out: Vec<String> = warnings.into_iter().collect();
    out.push(LOCAL_RUN.to_owned());
    if safe_outputs {
        out.push(SAFE_OUTPUTS_NOT_COLLECTED.to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_follow_the_warnings_and_name_safe_outputs_only_when_declared() {
        let warned = notices(["network: no firewall".to_owned()], true);
        assert_eq!(
            warned,
            vec![
                "network: no firewall".to_owned(),
                "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows".to_owned(),
                "safe-outputs: not collected yet; the run gets no safe-output tools and writes nothing to GitHub".to_owned(),
            ]
        );
        assert_eq!(notices([], false).len(), 1);
    }
}
