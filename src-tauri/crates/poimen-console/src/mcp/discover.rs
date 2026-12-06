//! `server/discover` of MCP `2026-07-28`: the revisions, the capabilities and the server info.

use serde_json::{Value, json};

use super::{Env, PROTOCOL_VERSIONS, STATELESS_VERSION, events, skills, tasks};

/// The capabilities of `server/discover`: `resources` and the Skills extension only with `mcp.skills`.
fn capabilities(env: &Env) -> Value {
    let mut c = json!({
        "tools": {},
        "extensions": {tasks::EXTENSION: {}, events::EXTENSION: {"listChanged": false}},
    });
    skills::declare(env, &mut c);
    c
}

pub(super) fn supported_versions() -> Vec<&'static str> {
    std::iter::once(STATELESS_VERSION)
        .chain(PROTOCOL_VERSIONS)
        .collect()
}

/// The answer of `server/discover`: revisions, capabilities and server info.
pub(super) fn discover(env: &Env) -> Value {
    json!({
        "supportedVersions": supported_versions(),
        "capabilities": capabilities(env),
        "serverInfo": {"name": "poimen", "version": env!("CARGO_PKG_VERSION")},
    })
}
