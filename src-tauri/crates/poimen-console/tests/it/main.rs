//! The integration tests of `poimen-console` as one binary, one module per area: each file of its own in
//! `tests/` would link the whole crate again. A new test file gets its `mod` line here.

#[cfg(unix)]
#[path = "support/agents_log.rs"]
mod agents_log;
#[cfg(unix)]
mod common;
#[cfg(unix)]
#[path = "support/mcp_session.rs"]
mod mcp_session;
#[cfg(unix)]
#[path = "support/opencode.rs"]
mod opencode;
#[cfg(unix)]
#[path = "support/serve_answered.rs"]
mod serve_answered;
#[path = "../../../../test-support/server_dir.rs"]
mod server_dir;
#[path = "../../../../test-support/shipped_features.rs"]
mod shipped_features;
#[path = "../../../../test-support/test_env.rs"]
mod test_env;

mod agent_log;
mod attach;
mod commands;
mod commands_space_tab;
mod commands_wait;
mod devices;
mod doctor;
mod machine;
mod mcp;
mod mcp_concurrency;
mod mcp_confirm_tasks;
mod mcp_cross_space;
mod mcp_events;
mod mcp_finished_worktree;
mod mcp_grant;
mod mcp_grant_lost;
mod mcp_grant_worktree;
mod mcp_lead;
mod mcp_limit_gate;
mod mcp_limits;
mod mcp_params;
mod mcp_read_terminal;
mod mcp_report;
mod mcp_resources;
mod mcp_revision;
mod mcp_runs;
mod mcp_sandbox;
mod mcp_shell;
mod mcp_skills;
mod mcp_space;
mod mcp_status_matrix;
mod mcp_stop;
mod mcp_task_repos;
mod mcp_tasks;
mod mcp_verify;
mod mcp_wait_any;
mod mcp_worktree_rule;
mod mcp_write;
mod mcp_write_terminal;
mod no_system_notifications;
mod sandbox_setup;
mod server_start;
mod server_start_bin;
mod session;
mod session_run;
mod settings_compat;
mod tui;
mod tui_copy;
mod tui_ended;
mod tui_grid;
mod tui_palette;
mod tui_reload;
mod tui_started_by;
mod tui_tab_click;
