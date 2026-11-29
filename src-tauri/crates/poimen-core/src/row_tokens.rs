//! The tokens a sidebar row of `sidebar.rows` can show.

/// Built-in row tokens; `$<name>` shows the herdr token `<name>`.
pub const ROW_TOKENS: &[&str] = &[
    "state_icon",
    "name",
    "state_text",
    "agent",
    "title",
    "branch",
    "dirty",
    "sync",
    "issue",
    "pr",
    "notification",
    "dir",
    "tab",
    "started_by",
    "memory",
];
