//! `poimen sandbox setup`: make a usable `srt` of the pinned version available on this machine
//! ([`poimen_core::sandbox_runtime`], ADR 0044).

use std::io::Write;

use poimen_core::sandbox_runtime::{self, Outcome, PINNED_VERSION, Setup, Source};

/// Runs the setup and prints what it did to `out`; `Err` is the reason it could not.
pub fn run(setup: &Setup<'_>, out: &mut dyn Write) -> Result<(), String> {
    let line = match sandbox_runtime::setup(setup)? {
        Outcome::Present(srt) => {
            let how = match srt.source {
                Source::DataDir => "already installed",
                Source::Path => "found on the PATH",
            };
            format!("srt {PINNED_VERSION} {how}: {}", srt.path.display())
        }
        Outcome::Installed { path, removed } => {
            let removed = match removed.is_empty() {
                true => String::new(),
                false => format!("\nremoved older versions: {}", removed.join(", ")),
            };
            format!(
                "installed srt {PINNED_VERSION}: {}{removed}",
                path.display()
            )
        }
    };
    writeln!(out, "{line}").map_err(|e| e.to_string())
}
