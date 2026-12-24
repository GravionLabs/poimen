//! The start line of a host: the command and the environment poimen adds to it.

use poimen_core::agent_events::DIR_ENV;
use poimen_protocol::host::{HostStart, SpawnSpec};
use poimen_protocol::{ENV_SOCKET, ENV_TERMINAL_ID};
use std::path::PathBuf;

use super::Spec;

/// Whether the server's environment names a locale: one of `LC_ALL`, `LC_CTYPE`, `LANG` with a
/// non-empty value. `var` reads one variable of the server's environment.
pub(crate) fn locale_set(var: impl Fn(&str) -> Option<String>) -> bool {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .any(|name| var(name).is_some_and(|v| !v.is_empty()))
}

/// The `LC_CTYPE` a child gets when the server has no locale: `UTF-8` on macOS (the only
/// spelling it knows), `C.UTF-8` on other Unix systems, none on Windows.
pub(crate) fn default_lc_ctype() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("UTF-8")
    } else if cfg!(unix) {
        Some("C.UTF-8")
    } else {
        None
    }
}

/// The start line of a host: the command, its directory and size, and the environment poimen
/// adds (`AGENT_EVENTS_DIR`, `POIMEN_SOCKET`, `POIMEN_TERMINAL_ID`, `TERM=xterm-256color` when
/// the server has none or a dumb one, `LC_CTYPE` when the server has no locale).
pub(crate) fn start_line(spec: &Spec<'_>, endpoint: PathBuf) -> HostStart {
    let mut env = spec.env.clone();
    if spec.term.is_none_or(|t| t.is_empty() || t == "dumb") {
        env.insert("TERM".to_string(), "xterm-256color".to_string());
    }
    if let (false, Some(ctype)) = (spec.locale_set, default_lc_ctype()) {
        env.insert("LC_CTYPE".to_string(), ctype.to_string());
    }
    if let Some(dir) = spec.events_dir {
        env.entry(DIR_ENV.to_string())
            .or_insert_with(|| dir.to_string_lossy().into_owned());
    }
    env.insert(
        ENV_SOCKET.to_string(),
        spec.child_socket.to_string_lossy().into_owned(),
    );
    env.insert(ENV_TERMINAL_ID.to_string(), spec.terminal_id.to_string());
    HostStart {
        endpoint,
        spawn: SpawnSpec {
            argv: spec.command.to_vec(),
            cwd: spec.cwd.to_string(),
            env,
            cols: spec.cols,
            rows: spec.rows,
        },
        orphan_timeout_ms: poimen_protocol::host::DEFAULT_ORPHAN_TIMEOUT_MS,
        ring_bytes: poimen_protocol::host::DEFAULT_RING_BYTES,
        exit_linger_ms: poimen_protocol::host::DEFAULT_EXIT_LINGER_MS,
    }
}
