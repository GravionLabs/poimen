//! The attach types of `terminal.attach` and `terminal.detach`, and the input and size of a terminal.

use serde::{Deserialize, Serialize};

/// How a connection attaches to a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachMode {
    /// Receives the output and size changes; cannot send input or resize.
    Observe,
    /// The one connection that sends input and sets the size.
    Control,
}

/// `terminal.attach`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalAttach {
    pub terminal_id: String,
    pub mode: AttachMode,
    /// With `control`: replace the current controller (which gets `terminal.detached` with
    /// reason `taken_over`) instead of failing with `conflict`.
    #[serde(default)]
    pub take_over: bool,
}

/// Result of `terminal.attach`. The records of the stream have a `seq` greater than `seq` here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachResult {
    pub terminal_id: String,
    pub seq: u64,
    pub cols: u16,
    pub rows: u16,
    pub mode: AttachMode,
    /// Base64 of the bytes that bring a fresh emulator of `cols` x `rows` to the current state
    /// (screen, scrollback, modes, cursor, title). Write it to the emulator as is.
    pub snapshot: String,
    /// The terminal has ended and the snapshot is its history from the log (#1195): `mode` is
    /// `observe`, no controller is possible and input is refused. Absent (false) otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
}

/// Why the server ended an attachment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetachReason {
    /// The client did not keep up; attach again for a fresh snapshot.
    Overflow,
    /// Another connection took over the control.
    TakenOver,
    /// The terminal was closed.
    Closed,
}

/// `terminal.set_draft` (#1163): the app's prompt bar for this terminal holds (or no longer holds)
/// unsent text. Sent on the attached connection: the draft belongs to it and ends with it. While a
/// draft is set the server does not hibernate the terminal's agent. Needs an attachment to the
/// terminal (`invalid_request` otherwise); an older server answers `unknown_method`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSetDraft {
    pub terminal_id: String,
    pub draft: bool,
}

/// `terminal.input`: bytes for the terminal of a controller or an unattached connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalInput {
    pub terminal_id: String,
    /// Written to the terminal as is (UTF-8).
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalResize {
    pub terminal_id: String,
    pub cols: u16,
    pub rows: u16,
}

/// `terminal.detach`: ends the attachment of this connection to `terminal_id`; the server
/// answers `{"detached": true}` and then closes the connection. For clients that cannot shut
/// a connection down themselves (named pipes on Windows).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalDetach {
    pub terminal_id: String,
}
