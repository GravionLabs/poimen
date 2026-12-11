//! The parameters of `space.create`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{SpaceIssue, SpaceRepo, TrustAnswer};

/// `space.create`. With `layout` (the default) the server resolves the layout of `cwd` (project
/// file, deprecated layout file, space template, `spaces.layout` of the user config, built-in
/// default), asks for trust in the project file when it has commands and builds the tabs and
/// splits itself; `layout: false` creates an empty space (the protocol 4 behavior).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceCreate {
    pub name: String,
    pub cwd: String,
    #[serde(default = "yes")]
    pub layout: bool,
    /// The user's answer to a `trust_required` result; absent on the first send.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust: Option<TrustAnswer>,
    /// Replaces the command of the layout's root pane (a task's command); typed into its shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Extra environment, added after the server's own variables (`POIMEN_SOCKET`, `POIMEN_TERMINAL_ID` stay).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// The issue the new space is linked to (#1478, additive); an older server ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<SpaceIssue>,
    /// The lane the new space starts in (#1374, a lane id); an older server ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// The repositories of a multi-repo task (#1907, ADR 0029); an older server ignores it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<SpaceRepo>,
}

fn yes() -> bool {
    true
}

impl SpaceCreate {
    /// A space without terminals.
    pub fn empty(name: impl Into<String>, cwd: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cwd: cwd.into(),
            layout: false,
            trust: None,
            command: None,
            env: BTreeMap::new(),
            issue: None,
            status: None,
            repos: Vec::new(),
        }
    }

    /// A space with the resolved layout, without a trust answer yet.
    pub fn with_layout(name: impl Into<String>, cwd: impl Into<String>) -> Self {
        Self {
            layout: true,
            ..Self::empty(name, cwd)
        }
    }
}
