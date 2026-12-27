use std::path::PathBuf;

use crate::{DEFAULT_SCROLLBACK, PtyHost, state_file_path};
use poimen_protocol as proto;

/// Where the server listens and keeps its spaces.
#[derive(Debug, Clone)]
pub struct Config {
    pub socket: PathBuf,
    pub state_file: PathBuf,
    /// The terminal history logs, one file per terminal (#973); default next to `state_file`.
    pub history_dir: PathBuf,
    /// Lines of scrollback kept per terminal for the attach snapshot.
    pub scrollback: usize,
    /// The user's home: its `~/.config/poimen/config.json` gives `space.create` the `trustedProjects`,
    /// `spaceTemplates`, `spaces.layout` and `harnesses` (and takes `trustedProjects`); `None`: none.
    pub home: Option<PathBuf>,
    /// How a new terminal's `poimen-pty-host` starts (ADR 0009): the binary beside the server, or in-process in tests.
    pub pty_host: PtyHost,
}

impl Config {
    /// The paths of this user (`POIMEN_SOCKET`, `POIMEN_STATE_DIR` override the defaults) and
    /// the scrollback (`POIMEN_SCROLLBACK`, lines, default [`DEFAULT_SCROLLBACK`]).
    pub fn from_env() -> Self {
        Self {
            socket: proto::socket_path(),
            state_file: state_file_path(),
            history_dir: state_file_path().with_file_name("history"),
            scrollback: std::env::var("POIMEN_SCROLLBACK")
                .ok()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(DEFAULT_SCROLLBACK),
            home: std::env::home_dir().filter(|h| !h.as_os_str().is_empty()),
            pty_host: PtyHost::beside_server(),
        }
    }
}
