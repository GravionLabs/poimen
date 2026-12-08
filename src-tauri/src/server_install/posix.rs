//! The install on a Linux or macOS machine (ADR 0013): `sh` commands, binaries in `~/.local/bin`.

use super::{CONSOLE_MARKER, Names, PlanStep};

/// The staging directory of an install, inside the target directory (same file system for `mv`).
pub(super) const STAGE: &str = "\"$HOME/.local/bin/.poimen-install\"";
pub(super) const DIR: &str = "\"$HOME/.local/bin\"";

/// `'text'` for `sh`.
pub(super) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The ssh command that runs `script` in `sh`, whatever the login shell is.
pub(super) fn sh(script: &str) -> String {
    format!("sh -c {}", quote(script))
}

/// What removes the staging directory.
pub(super) fn cleanup() -> String {
    format!("rm -rf {STAGE}")
}

/// The steps with their exact commands for this channel's binaries.
pub(super) fn steps(names: &Names) -> Vec<PlanStep> {
    let Names {
        server,
        host,
        agent_scripts: scripts,
        console,
    } = names;
    vec![
        PlanStep {
            id: "mkdir",
            label: "Create the target directory",
            command: format!("mkdir -p {DIR} && rm -rf {STAGE} && mkdir {STAGE}"),
        },
        PlanStep {
            id: "copy",
            label: "Copy the archive and unpack it into a staging directory",
            command: format!("tar -xzf - -C {STAGE}"),
        },
        PlanStep {
            id: "verify",
            label: "Check the staged binaries (--version)",
            command: format!(
                "cd {STAGE} && chmod 755 {server} {host} {scripts} && ./{server} --version && ./{host} --version && ./{scripts} --version && if [ -e {console} ]; then chmod 755 {console} && echo {CONSOLE_MARKER} && ./{console} --version; fi"
            ),
        },
        PlanStep {
            id: "move",
            label: "Move them into place",
            command: format!(
                "{{ [ ! -e {STAGE}/{console} ] || mv -f {STAGE}/{console} {DIR}/{console}; }} && mv -f {STAGE}/{scripts} {DIR}/{scripts} && mv -f {STAGE}/{host} {DIR}/{host} && mv -f {STAGE}/{server} {DIR}/{server} && rmdir {STAGE}"
            ),
        },
        PlanStep {
            id: "path",
            label: "Check that a non-interactive ssh finds the new server first",
            command: format!("p=$(command -v {server}) && [ \"$p\" = {DIR}/{server} ]"),
        },
    ]
}
