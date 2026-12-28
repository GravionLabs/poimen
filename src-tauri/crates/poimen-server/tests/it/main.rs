//! The integration tests of `poimen-server` as one binary, one module per area: each file of its own in
//! `tests/` would link the whole crate again. A new test file gets its `mod` line here.

#[path = "../../../../test-support/server_dir.rs"]
mod server_dir;
#[path = "../../../../test-support/shipped_features.rs"]
mod shipped_features;
#[path = "../../../../test-support/test_env.rs"]
mod test_env;

mod adopt;
mod adopt_late;
mod adopt_parallel;
mod agent;
mod agent_answer;
mod agent_error_reset;
mod agent_model;
mod agent_prompt;
mod agent_silent;
mod agent_times;
mod agent_transcript;
mod attach;
mod awake;
mod clients;
mod dependencies;
mod devices;
mod file_write;
mod grants_restart;
mod hibernate;
mod history;
mod hooks;
mod hooks_windows;
mod isolation;
mod lifecycle;
mod limits;
mod locale;
mod mark_seen;
mod memory;
mod notify;
mod osc_status;
mod pairing;
mod ports;
mod previous_release;
mod processes;
mod pty_host;
mod relay_client;
mod repo_roots;
mod repos;
mod resources;
mod resume_ended;
mod runs;
mod sandbox;
mod sandbox_access;
mod schedule;
mod scripts;
mod server_dir_guard;
mod setup_hold;
mod slow_start;
mod space_apply_layout;
mod space_create;
mod space_repos;
mod space_status;
mod stdio;
mod tab_parents;
mod tabs;
mod tokens;
mod typed_line;
mod verify;
