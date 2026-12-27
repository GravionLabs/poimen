//! Project-side logic shared by the app, the console and `poimen-server`, free of Tauri: the
//! project file, trust in it, space templates, remote parsing and the pure part of the pane
//! layout, plus what they need (task modes, harnesses, agent actions, the GUI `PATH`, and the
//! settings parsers and the in-place config editor), and the agent-events reducer of the
//! Deliver panel.

pub mod accounts;
pub mod agent_actions;
pub mod agent_events;
pub mod agent_sessions;
mod az_process;
pub mod azure_devops;
pub mod board_lanes;
pub mod bots;
pub mod bounded;
pub mod branch_worktree;
pub mod budgets;
pub mod check_log;
pub mod codex;
pub mod copilot;
pub mod copilot_quota;
pub mod detect;
mod fetched_ref;
pub mod finished_worktree;
pub mod gh_aw;
pub mod gh_aw_events;
pub mod gh_aw_runs;
pub mod gh_aw_schedule;
pub mod git;
pub mod git_command;
pub mod github;
pub mod github_conditional;
#[cfg(test)]
mod github_host_tests;
pub mod github_hosts;
pub mod github_remote;
pub mod github_runner;
pub mod github_triggers;
pub mod grid_size;
pub mod gui_path;
pub mod harness;
pub mod headless;
pub mod item_link;
pub mod item_preview;
pub mod jsonc;
pub mod keep_awake;
pub mod label_icons;
pub mod layout;
pub mod leading_labels;
pub mod limit_gate;
pub mod machines;
pub mod multi_task;
pub mod multi_task_cleanup;
pub mod notify;
pub mod order;
mod paths;
pub mod pr_watch;
mod pr_worktree;
pub mod project;
pub mod project_env;
pub mod project_runner;
pub mod project_verify;
pub mod rate_limit_event;
pub mod relay;
pub mod release_download;
pub mod remote;
pub mod remote_git;
pub mod repo_list;
pub mod repos;
pub mod row_tokens;
pub mod run_commands;
pub mod sandbox_checks;
pub mod sandbox_hosts;
pub mod sandbox_profile;
pub mod sandbox_roots;
pub mod sandbox_runtime;
pub mod schedules;
pub mod schemes;
pub mod script_runner;
pub mod script_trust;
pub mod script_watch;
pub mod settings;
pub mod skill_stubs;
pub mod snapshot;
pub mod source_roots;
pub mod space_layout;
pub mod ssh_config;
pub mod systemd_scope;
pub mod task_reach;
pub mod task_start;
pub mod tasks;
pub mod templates;
pub mod terminal_history;
pub mod terminal_priority;
pub mod transcripts;
pub mod trust;
pub mod typed_line;
pub mod usage;
pub mod worktree;
mod worktree_cleanup;
pub mod worktree_copy;
pub mod worktree_dir;
mod worktree_names;
mod worktree_remove;
pub mod worktree_rule;
pub mod wsl;

#[cfg(test)]
mod test_dir;
#[cfg(test)]
#[path = "../../../test-support/test_env.rs"]
mod test_env;
