use std::path::PathBuf;

use crate::PtyHost;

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
