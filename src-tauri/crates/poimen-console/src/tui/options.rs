//! What the TUI is started with and how it ends.

use std::io::Write;
use std::sync::{Arc, Mutex};

use ratatui::buffer::Buffer;

use super::actions;
use super::config::Config;

/// The terminal the TUI runs in, for the sequences that are no part of a frame.
pub type Outer = Arc<Mutex<dyn Write + Send>>;

pub struct Options {
    pub config: Config,
    /// The home directory, shown as `~` in paths.
    pub home: Option<String>,
    /// The terminal the TUI itself runs in (`POIMEN_TERMINAL_ID`): never attached to.
    pub own_terminal: Option<String>,
    /// The server is that of a machine (`--machine`): a space's directory is a path there, so
    /// its project file and trust are not read from the local disk and no task is started.
    pub machine: bool,
    /// Receives a copy of every drawn frame (tests read the screen through it).
    pub mirror: Option<Arc<Mutex<Buffer>>>,
    /// Where the task picker reads issues from; `None`: `gh` (cached under the home directory).
    pub issues: Option<actions::IssueSource>,
    /// Gets the text a pane copied (OSC 52).
    pub outer: Outer,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The detach key; every terminal keeps running.
    Detached,
    /// `stop` was set (a signal).
    Interrupted,
    /// The event connection to the server ended.
    ServerGone(String),
}
