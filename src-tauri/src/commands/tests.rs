//! The registered commands: none lost in the move out of `lib.rs` (#1659), none twice, and each
//! group in alphabetical order so additions land on different lines.

use std::collections::BTreeSet;

use super::GROUPS;

/// The command names `lib.rs` registered before the move, without the ones removed since
/// (`usage_claude`, #1512).
const BEFORE_THE_MOVE: &[&str] = &[
    "agent_action_plan",
    "agent_confirm_answer",
    "agent_grant_answer",
    "agent_grant_revoke",
    "agent_grants",
    "agent_prompt",
    "agent_rename",
    "agent_scripts_program",
    "agent_start",
    "agent_worktree_rule_answer",
    "app_channel",
    "app_quit",
    "app_updates",
    "app_version",
    "auto_restart_server",
    "backend_info",
    "branch_pulls",
    "branch_worktree",
    "changes_abort_operation",
    "changes_commit",
    "changes_continue_operation",
    "changes_create_pull_request",
    "changes_discard",
    "changes_draft_pull_request",
    "changes_file",
    "changes_findings",
    "changes_generate_cancel",
    "changes_generate_message",
    "changes_list",
    "changes_pr_state",
    "changes_push",
    "changes_stage",
    "changes_update_pull_request_body",
    "changes_write_comments",
    "clear_terminal_font_size",
    "close_terminal",
    "create_space",
    "default_spaces_layout",
    "deliver_available",
    "deliver_plan",
    "deliver_run_command",
    "deliver_start",
    "deliver_watch",
    "detected_entries",
    "detected_run",
    "ensure_backend",
    "fs_create",
    "fs_list",
    "fs_pane_file",
    "fs_pane_root",
    "fs_rename",
    "fs_search",
    "fs_trash",
    "fs_unwatch",
    "fs_watch",
    "get_agent_actions",
    "get_color_schemes",
    "get_harnesses",
    "get_settings",
    "get_task_modes",
    "get_worktree_rule",
    "git_fetch",
    "git_fetch_all",
    "github_aw_runs",
    "github_check_log",
    "github_issue_action",
    "github_issue_change_parent",
    "github_issue_create",
    "github_issue_detail",
    "github_issue_edit",
    "github_issues",
    "github_labels",
    "github_milestones",
    "github_milestone_title",
    "github_milestone_write",
    "github_pr_action",
    "github_pr_auto_merge",
    "github_pr_ci_log",
    "github_pr_disable_auto_merge",
    "github_pr_edit",
    "github_pr_merge",
    "github_pr_rerun",
    "github_pull_detail",
    "github_pulls",
    "github_repo",
    "git_pull",
    "hooks_install",
    "hooks_status",
    "layout_export",
    "layout_import",
    "list_agent_sessions",
    "list_child_dirs",
    "list_dirs",
    "list_machines",
    "local_check",
    "machine_check",
    "machine_create_space",
    "machine_install_cancel",
    "machine_install_plan",
    "machine_install_run",
    "machine_remove",
    "machine_repo_ensure",
    "machine_save",
    "machine_snapshot",
    "machine_task_cleanup",
    "machine_task_tab",
    "machine_worktree_create",
    "multi_task_cleanup",
    "multi_task_cleanup_plan",
    "multi_task_worktrees",
    "notify_test",
    "open_in_editor",
    "open_terminal",
    "pane_close",
    "pane_mark_seen",
    "pane_rename",
    "pane_restart",
    "pane_split",
    "paste_image",
    "preview_read",
    "preview_unwatch",
    "preview_watch",
    "preview_write",
    "project_config",
    "project_entries",
    "project_file",
    "project_run",
    "project_save",
    "project_teardown",
    "pr_worktree",
    "quit_and_stop_server",
    "rebuild_space",
    "reconnect_machine",
    "remove_spaces_layout",
    "repo_group_states",
    "repo_info",
    "repo_prefix",
    "repo_root",
    "resolve_file_links",
    "resolve_space_template",
    "restart_server",
    "revoke_project",
    "scan_repo_folder",
    "schedules_ack_alerts",
    "schedules_alerts",
    "schedules_list",
    "scripts_create",
    "scripts_delete",
    "scripts_duplicate",
    "scripts_list",
    "scripts_read",
    "scripts_remote_list",
    "scripts_remote_run",
    "scripts_remote_trust",
    "scripts_remote_trust_ask",
    "scripts_run",
    "scripts_save",
    "scripts_schedules_reconcile",
    "scripts_trust",
    "scripts_trust_ask",
    "scripts_unwatch",
    "scripts_watch",
    "seed_space_defaults",
    "server_log_path",
    "server_socket_path",
    "set_board_lanes",
    "set_claude_classic_renderer",
    "set_cloud_poll_seconds",
    "set_color_schema",
    "set_deliver_enabled",
    "set_explorer_roots",
    "set_explorer_show_hidden",
    "set_file_links_open",
    "set_github_hosts",
    "set_keep_awake",
    "set_layouts",
    "set_needs_you_labels",
    "set_palette",
    "set_pinned_scripts",
    "set_remove_finished_worktrees",
    "set_repo_colors",
    "set_repo_groups",
    "set_schedule_enabled",
    "set_schedules_paused",
    "set_script_schedule_enabled",
    "set_shortcut",
    "set_sidebar_sort",
    "set_snippets",
    "set_sound",
    "set_source_roots",
    "set_spaces_layout",
    "set_space_templates",
    "set_terminal_colors",
    "set_terminal_font_family",
    "set_terminal_font_size",
    "set_terminal_history",
    "set_theme",
    "settings_export",
    "settings_import_apply",
    "settings_import_plan",
    "set_ui_font_family",
    "set_ui_font_size",
    "set_unsaved",
    "setup_agents",
    "set_worktree_rule",
    "skill_stubs_install",
    "skill_stubs_plan",
    "snapshot",
    "sound_file",
    "space_close",
    "space_rename",
    "space_set_status",
    "ssh_config_hosts",
    "subagents_unwatch",
    "subagents_watch",
    "tab_close",
    "tab_focus",
    "tab_rename",
    "tab_resize_split",
    "task_cleanup",
    "task_issues",
    "task_plan",
    "task_tab",
    "task_worktree",
    "terminal_create",
    "terminal_draft",
    "terminal_input",
    "terminal_processes",
    "terminal_resize",
    "terminal_resources",
    "terminal_type",
    "tokens_unwatch",
    "tokens_watch",
    "update_check",
    "update_install",
    "worktree_branches",
];

/// The name the frontend invokes: the last segment of the path (`stringify!` spaces the `::`).
fn name(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path).trim()
}

fn names() -> Vec<&'static str> {
    GROUPS
        .iter()
        .flat_map(|(_, paths)| paths.iter().map(|p| name(p)))
        .collect()
}

#[test]
fn every_command_registered_before_the_move_is_still_registered() {
    let registered: BTreeSet<_> = names().into_iter().collect();
    let missing: Vec<_> = BEFORE_THE_MOVE
        .iter()
        .filter(|n| !registered.contains(*n))
        .collect();
    assert!(missing.is_empty(), "not registered: {missing:?}");
}

#[test]
fn no_command_is_registered_twice() {
    let mut seen = BTreeSet::new();
    let twice: Vec<_> = names().into_iter().filter(|n| !seen.insert(*n)).collect();
    assert!(twice.is_empty(), "registered twice: {twice:?}");
}

#[test]
fn the_commands_of_each_group_are_in_alphabetical_order() {
    for (group, paths) in GROUPS {
        let listed: Vec<_> = paths.iter().map(|p| name(p)).collect();
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        assert_eq!(listed, sorted, "group {group}");
    }
}

#[test]
fn the_groups_are_in_alphabetical_order() {
    let listed: Vec<_> = GROUPS.iter().map(|(group, _)| *group).collect();
    let mut sorted = listed.clone();
    sorted.sort_unstable();
    assert_eq!(listed, sorted);
}
