//! The step of an agent in the sidebar, as the app shows it.

use poimen_client::protocol::Terminal;

/// The `step` token, else its older name `deliver_step`; an empty one counts as unset.
pub(super) fn agent(t: &Terminal) -> Option<String> {
    ["step", "deliver_step"]
        .iter()
        .filter_map(|name| t.tokens.get(*name))
        .find(|value| !value.trim().is_empty())
        .cloned()
}

/// What `$name` shows in a row layout: `$step` and `$deliver_step` both show the step.
pub(super) fn named(t: &Terminal, name: &str) -> Option<String> {
    match name {
        "step" | "deliver_step" => agent(t),
        _ => t.tokens.get(name).cloned(),
    }
}
