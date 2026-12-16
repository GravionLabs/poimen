//! The `code` of an error response (`docs/protocol.md`, Error codes).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The line is not JSON.
    ParseError,
    /// JSON, but not a request (no `id` or `method`).
    InvalidRequest,
    UnknownMethod,
    /// The `params` do not fit the method.
    InvalidParams,
    /// A space or terminal id that does not exist.
    NotFound,
    /// The terminal exists but its process has exited.
    Exited,
    /// The shell or command could not be started.
    SpawnFailed,
    /// The request needs the controller of the terminal and this connection is not it (an
    /// observer's input or resize, a resize while another connection controls).
    NotController,
    /// The terminal already has a controller and the attach did not ask to take over.
    Conflict,
    /// The connection may not call this method: a device connection outside its list (ADR 0037).
    NotAllowed,
    Internal,
}
