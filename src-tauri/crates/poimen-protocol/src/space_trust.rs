//! The trust handshake of `space.create` and `space.apply_layout`.

use serde::{Deserialize, Serialize};

use crate::SplitDirection;

/// The answer to a [`TrustRequired`]: `{"kind": "trust", "hash": ...}` runs the project
/// commands (valid only for that content hash, which the server then stores in
/// `trustedProjects`), `{"kind": "without"}` builds the panes without them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrustAnswer {
    Trust { hash: String },
    Without,
}

/// One command of a project file, for the trust prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustCommand {
    /// Where it comes from (`setup`, `layout: pane "agent"`, ...).
    pub what: String,
    pub command: String,
}

/// A pane of the layout a space would get.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutPane {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Absent for the root pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<LayoutSplit>,
}

/// How a pane of a layout splits an earlier one (`from`, by name).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutSplit {
    pub from: String,
    pub direction: SplitDirection,
    /// The share the split pane keeps.
    pub ratio: f64,
}

/// `trust_required` of a `space.create` result: the project file has commands that are not
/// trusted. Nothing was created; the client asks the user and sends `space.create` again with
/// `trust`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrustRequired {
    /// The repository root the trust is stored for.
    pub root: String,
    /// The files read, for display.
    pub files: Vec<String>,
    /// SHA-256 of the files' content, the `hash` of a `trust` answer.
    pub hash: String,
    pub commands: Vec<TrustCommand>,
    /// The layout that would be built with the commands; absent when the project layout is
    /// invalid (the space then gets one pane).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Vec<LayoutPane>>,
}
