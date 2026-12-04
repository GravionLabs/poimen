//! The trust handshake of `space.create` and `space.apply_layout`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{SpaceCreated, SplitDirection};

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

/// `space.apply_layout` (protocol 6): builds a layout into an existing space as new tabs, after
/// the same trust handshake as `space.create`. Without `preset` the layout is the one the server
/// resolves for `cwd` like `space.create` does (rebuilding a space whose terminals are gone),
/// with the project's `setup` tab; with `preset` it is that preset of the project file (one new
/// tab, no setup).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceApplyLayout {
    pub space_id: String,
    /// Defaults to the space's `cwd`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The name of a preset of the project file; absent: the resolved layout of the space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// The user's answer to a `trust_required` result; absent on the first send.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust: Option<TrustAnswer>,
    /// Extra environment, added after the server's own variables (`POIMEN_SOCKET`, `POIMEN_TERMINAL_ID` stay).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

impl SpaceApplyLayout {
    /// The resolved layout of the space, in its own directory, without a trust answer yet.
    pub fn resolved(space_id: impl Into<String>) -> Self {
        Self {
            space_id: space_id.into(),
            cwd: None,
            preset: None,
            trust: None,
            env: BTreeMap::new(),
        }
    }

    /// The preset `name` of the project file, without a trust answer yet.
    pub fn preset(space_id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            preset: Some(name.into()),
            ..Self::resolved(space_id)
        }
    }
}

/// Result of `space.apply_layout`: the space with the tabs it built (only the new ones, in
/// order), or the trust question (nothing created).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SpaceApplyLayoutResult {
    TrustRequired { trust_required: TrustRequired },
    Applied(SpaceCreated),
}
