//! The commands a built layout types into its panes (`space.create`, `space.apply_layout`), typed
//! once the lock is released, and `setupPolicy: "wait"` (#992): the root pane's command is taken
//! out of them and held ([`crate::held`]) until the setup reported `ok` through a marker file.

use poimen_core::typed_line::{self, Shell};
use poimen_protocol::SpaceCreated;

use crate::held::HeldCommand;
use crate::{now_millis, pty};

/// Types the commands of a built layout once the lock is released (a write may block on a full
/// PTY); one that cannot be typed is a warning.
pub(crate) fn type_commands(typing: Vec<Typing>, created: &mut SpaceCreated) {
    for typed in typing {
        if let Err(e) = typed
            .writer
            .write(typed_line::typed(&typed.command).as_bytes())
        {
            created.warnings.push(format!(
                "pane \"{}\": the command was not typed: {e}",
                typed.pane
            ));
            if typed.setup {
                created.setup_started = false;
            }
        }
    }
}

/// A command to type into a pane of a new space.
pub(crate) struct Typing {
    pub(crate) pane: String,
    pub(crate) terminal: String,
    pub(crate) writer: pty::PtyWriter,
    pub(crate) command: String,
    pub(crate) setup: bool,
    /// The root pane's command (the one `setupPolicy: "wait"` holds back).
    pub(crate) root: bool,
}

/// Which pane a command belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Pane,
    /// The first pane of the first tab, the one `setupPolicy: "wait"` holds back.
    Root,
    Setup,
}

/// Quotes `text` for a POSIX shell, or single-quotes it for PowerShell with `powershell`.
pub(crate) fn quote(text: &str, powershell: bool) -> String {
    let shell = if powershell {
        Shell::PowerShell
    } else {
        Shell::Posix
    };
    shell.quoted(text)
}

/// `setup` typed so that it leaves `ok` or `fail` in `marker` when it ends.
pub(crate) fn marked_setup(setup: &str, marker: &std::path::Path, powershell: bool) -> String {
    let m = quote(&marker.to_string_lossy(), powershell);
    if powershell {
        format!(
            "{setup}; if ($?) {{ Set-Content -NoNewline -Path {m} -Value ok }} else {{ Set-Content -NoNewline -Path {m} -Value fail }}"
        )
    } else {
        format!("{setup} && echo ok > {m} || echo fail > {m}")
    }
}

/// `setupPolicy: "wait"`: takes the root pane's command out of `typing` and returns it with its
/// terminal, to be held until the setup (typed into the terminal `setup_terminal`) reported `ok`;
/// the setup command reports its end through the marker file.
pub(crate) fn hold_root(
    typing: &mut Vec<Typing>,
    setup_terminal: &str,
) -> Option<(String, HeldCommand)> {
    let root = typing.remove(typing.iter().position(|t| t.root)?);
    // Terminal ids repeat across servers: the process id and the time keep two setups apart.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let marker = std::env::temp_dir().join(format!(
        "poimen-setup-{}-{setup_terminal}-{nanos}",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&marker);
    for t in typing {
        if t.setup {
            t.command = marked_setup(&t.command, &marker, cfg!(windows));
        }
    }
    let held = HeldCommand {
        command: root.command,
        marker,
        since_ms: now_millis(),
    };
    Some((root.terminal, held))
}
