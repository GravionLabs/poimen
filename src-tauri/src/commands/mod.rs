//! The Tauri commands of the app: the commands that used to live in `lib.rs`, one module per area,
//! and the one handler list of every command (#1659).
//!
//! A new command is a `pub(crate)` function with `#[tauri::command]` in its area module (or in the
//! module of its feature) plus one line at its alphabetical place (by command name) in its group of
//! [`handler`].

pub(crate) mod agents;
pub(crate) mod app;
pub(crate) mod changes;
pub(crate) mod github;
pub(crate) mod items;
pub(crate) mod machines;
pub(crate) mod sandbox;
pub(crate) mod settings;
pub(crate) mod spaces;
pub(crate) mod tasks;
pub(crate) mod terminals;
pub(crate) mod transcripts;

use crate::{
    accounts, agent_grants, agent_scripts_bin, agent_session, agent_settings, bots,
    changes_content, changes_files, changes_git, clipboard, commit_message, deep_link,
    deliver_command, deliver_start, devices, editor, file_ops, file_preview, file_write, files,
    gh_aw_cloud, hooks, layout_file, limits, notify_settings, pane_commands, paste, pr_watch,
    project, pull_request, quit, release_notes, remote_files, remote_source, repo_groups,
    review_threads, schedules, scripts, server_auto_restart, server_paths, server_recovery,
    settings_write, setup_checks, skill_stubs, snippets, source_roots, space_create, space_status,
    stream_commands, system_notifications, task_start, terminal_colors, terminal_resources,
    updater, worktree_commands,
};

/// Builds [`handler`] and [`GROUPS`] from one list: a group per area, its commands by path.
macro_rules! commands {
    ($($group:ident { $($($segment:ident)::+,)+ })+) => {
        /// The invoke handler of every command; `run()` passes it to `invoke_handler`.
        pub(crate) fn handler()
        -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
            tauri::generate_handler![$($($($segment)::+),+),+]
        }

        /// The registered commands by group, as written in the list (`module::command`).
        #[cfg(test)]
        pub(crate) const GROUPS: &[(&str, &[&str])] =
            &[$((stringify!($group), &[$(stringify!($($segment)::+)),+])),+];
    };
}

commands! {
    // Agents: start, actions, grants, hooks, sessions, skill stubs (agents-and-hooks.md).
    agents {
        agents::agent_action_plan,
        agent_session::agent_answer,
        agent_grants::agent_confirm_answer,
        agent_grants::agent_grant_answer,
        agent_grants::agent_grant_revoke,
        agent_grants::agent_grants,
        agent_session::agent_prompt,
        agents::agent_prompt_plan,
        agents::agent_rename,
        agents::agent_start,
        agent_grants::agent_worktree_rule_answer,
        agents::get_agent_actions,
        agent_session::get_harnesses,
        agent_grants::get_worktree_rule,
        hooks::hooks_install,
        hooks::hooks_status,
        agent_session::list_agent_sessions,
        agent_grants::set_worktree_rule,
        skill_stubs::skill_stubs_install,
        skill_stubs::skill_stubs_plan,
    }
    // App and backend: snapshot, server start and restart, quit, updater, setup (backend-and-server.md).
    app {
        app::app_channel,
        quit::app_quit,
        app::app_updates,
        app::app_version,
        server_auto_restart::auto_restart_server,
        app::backend_info,
        app::ensure_backend,
        limits::limits_get,
        limits::limits_release,
        limits::limits_start_gate,
        setup_checks::local_check,
        quit::quit_and_stop_server,
        server_recovery::recover_server,
        release_notes::release_notes,
        app::restart_server,
        server_paths::server_log_path,
        server_paths::server_socket_path,
        quit::set_unsaved,
        setup_checks::setup_agents,
        app::snapshot,
        updater::update_check,
        updater::update_install,
    }
    // Changes tab, commits, pull request drafts, fetch and pull (changes-and-git.md).
    changes {
        changes_git::changes_abort_operation,
        changes_git::changes_commit,
        changes_git::changes_continue_operation,
        pull_request::changes_create_pull_request,
        changes_git::changes_discard,
        pull_request::changes_draft_pull_request,
        changes_content::changes_file,
        changes_files::changes_findings,
        commit_message::changes_generate_cancel,
        commit_message::changes_generate_message,
        changes_files::changes_guide,
        changes::changes_list,
        pull_request::changes_pr_state,
        changes_git::changes_push,
        review_threads::changes_review_threads,
        changes_git::changes_stage,
        pull_request::changes_update_pull_request_body,
        changes::changes_write_comments,
        changes::git_fetch,
        changes::git_fetch_all,
        changes::git_pull,
        remote_source::remote_source,
        changes::repo_info,
    }
    // Files: tree, preview, editing, file links (frontend/terminal-view.md).
    files {
        file_ops::fs_create,
        files::fs_list,
        files::fs_pane_file,
        files::fs_pane_root,
        file_ops::fs_rename,
        files::fs_search,
        file_ops::fs_trash,
        files::fs_unwatch,
        files::fs_watch,
        files::list_child_dirs,
        editor::open_in_editor,
        file_preview::preview_read,
        file_preview::preview_unwatch,
        file_preview::preview_watch,
        file_write::preview_write,
        editor::resolve_file_links,
    }
    // GitHub views, the task picker and item links (github.md).
    github {
        github::azure_pulls,
        github::azure_repo,
        github::azure_work_items,
        github::branch_pulls,
        gh_aw_cloud::gh_aw_cloud_cancel,
        gh_aw_cloud::gh_aw_cloud_info,
        gh_aw_cloud::gh_aw_cloud_result,
        gh_aw_cloud::gh_aw_cloud_run,
        gh_aw_cloud::gh_aw_cloud_trial,
        github::github_aw_runs,
        pull_request::github_check_log,
        github::github_configured_icons,
        github::github_issue_action,
        github::github_issue_change_parent,
        github::github_issue_create,
        github::github_issue_detail,
        github::github_issue_edit,
        github::github_issues,
        github::github_label_icons,
        github::github_labels,
        github::github_leading_labels,
        github::github_milestone_title,
        github::github_milestone_write,
        github::github_milestones,
        github::github_pr_action,
        github::github_pr_auto_merge,
        github::github_pr_ci_log,
        github::github_pr_disable_auto_merge,
        pull_request::github_pr_edit,
        github::github_pr_merge,
        github::github_pr_rerun,
        github::github_pull_detail,
        github::github_pulls,
        github::github_repo,
        items::item_link_parse,
        deep_link::item_link_take,
        items::item_preview,
        pr_watch::pr_watch_ack,
        pr_watch::pr_watch_list,
        pr_watch::pr_watch_set,
        github::task_issues,
    }
    // Remote machines (remote-machines.md).
    machines {
        devices::device_list,
        devices::device_pair_confirm,
        devices::device_pair_start,
        devices::device_revoke,
        devices::device_set,
        devices::get_relay_url,
        machines::list_machines,
        setup_checks::machine_check,
        space_create::machine_create_space,
        machines::machine_install_cancel,
        machines::machine_install_plan,
        machines::machine_install_run,
        machines::machine_remove,
        machines::machine_repo_ensure,
        sandbox::machine_sandbox_cancel,
        sandbox::machine_sandbox_plan,
        sandbox::machine_sandbox_run,
        sandbox::machine_sandbox_status,
        machines::machine_save,
        machines::machine_snapshot,
        machines::machine_task_cleanup,
        machines::machine_task_tab,
        machines::machine_worktree_create,
        machines::reconnect_machine,
        sandbox::sandbox_checks,
        sandbox::sandbox_setup,
        sandbox::sandbox_sources,
        sandbox::sandbox_status,
        devices::set_relay_url,
        machines::ssh_config_hosts,
    }
    // Agent scripts and their schedules (agents-and-hooks.md).
    scripts {
        agent_scripts_bin::agent_scripts_program,
        bots::bots_create,
        bots::bots_home_dir,
        schedules::schedules_ack_alerts,
        schedules::schedules_alerts,
        schedules::schedules_list,
        scripts::edit::scripts_create,
        scripts::edit::scripts_delete,
        scripts::edit::scripts_duplicate,
        scripts::scripts_list,
        scripts::edit::scripts_read,
        scripts::remote::scripts_remote_list,
        scripts::remote::scripts_remote_run,
        scripts::remote::scripts_remote_trust,
        scripts::remote::scripts_remote_trust_ask,
        scripts::run::scripts_run,
        scripts::safe_outputs::scripts_safe_output_apply,
        scripts::safe_outputs::scripts_safe_output_drop,
        scripts::run::scripts_safe_outputs,
        scripts::safe_outputs::scripts_safe_outputs_preview,
        scripts::edit::scripts_save,
        scripts::schedule::scripts_schedules_reconcile,
        scripts::schedule::scripts_trust,
        scripts::schedule::scripts_trust_ask,
        scripts::scripts_unwatch,
        scripts::scripts_watch,
        schedules::set_schedule_enabled,
        schedules::set_schedules_paused,
        schedules::set_script_schedule_enabled,
    }
    // User settings, import and export, layouts, color schemes, sounds (settings.md).
    settings {
        accounts::account_add,
        accounts::account_login,
        accounts::account_remove,
        settings::clear_terminal_font_size,
        settings::get_color_schemes,
        settings::get_settings,
        layout_file::layout_export,
        layout_file::layout_import,
        notify_settings::notify_test,
        settings_write::remove_spaces_layout,
        crate::repo_roots_commands::repo_clone,
        repo_groups::repo_group_states,
        crate::repo_roots_commands::repo_list,
        settings_write::revoke_project,
        repo_groups::scan_repo_folder,
        settings_write::set_board_lanes,
        agent_settings::set_claude_classic_renderer,
        settings_write::set_cloud_poll_seconds,
        settings_write::set_color_schema,
        agent_settings::set_deliver_enabled,
        settings::set_explorer_roots,
        settings_write::set_explorer_show_hidden,
        settings_write::set_file_links_open,
        agent_settings::set_github_hosts,
        agent_settings::set_github_issue_mirror,
        agent_settings::set_keep_awake,
        settings_write::set_layouts,
        settings_write::set_needs_you_labels,
        settings_write::set_palette,
        settings_write::set_pinned_scripts,
        agent_settings::set_remove_finished_worktrees,
        settings_write::set_repo_colors,
        repo_groups::set_repo_groups,
        agent_settings::set_sandbox,
        settings_write::set_shortcut,
        settings_write::set_sidebar_sort,
        snippets::set_snippets,
        crate::settings::set_sound,
        source_roots::set_source_roots,
        settings_write::set_space_templates,
        settings_write::set_spaces_layout,
        settings_write::set_system_notification,
        settings::set_terminal_font_family,
        settings::set_terminal_font_size,
        agent_settings::set_terminal_history,
        agent_settings::set_terminal_priority,
        settings::set_theme,
        settings::set_ui_font_family,
        settings::set_ui_font_size,
        agent_settings::set_workflow_sandbox,
        settings_write::settings_export,
        settings::settings_import_apply,
        settings::settings_import_plan,
        settings::sound_file,
        system_notifications::system_notify,
    }
    // Spaces, templates, the project file (spaces-and-layouts.md).
    spaces {
        space_create::create_space,
        spaces::default_spaces_layout,
        project::detected_entries,
        project::detected_run,
        spaces::list_dirs,
        spaces::project_config,
        project::project_entries,
        spaces::project_file,
        project::project_run,
        spaces::project_save,
        spaces::project_teardown,
        spaces::rebuild_space,
        project::repo_prefix,
        project::repo_root,
        spaces::resolve_space_template,
        spaces::seed_space_defaults,
        spaces::space_close,
        space_status::space_rename,
        space_status::space_set_status,
    }
    // Tasks and worktrees (spaces-and-layouts.md).
    tasks {
        worktree_commands::branch_worktree,
        tasks::get_task_modes,
        worktree_commands::multi_task_cleanup,
        worktree_commands::multi_task_cleanup_plan,
        worktree_commands::multi_task_worktrees,
        worktree_commands::pr_worktree,
        worktree_commands::task_cleanup,
        tasks::task_plan,
        task_start::task_tab,
        worktree_commands::task_worktree,
        worktree_commands::worktree_branches,
    }
    // Panes, tabs and terminal streams (backend-and-server.md).
    terminals {
        clipboard::clipboard_write_text,
        terminals::close_terminal,
        terminals::open_terminal,
        terminals::pane_close,
        pane_commands::pane_mark_seen,
        pane_commands::pane_rename,
        terminals::pane_restart,
        terminals::pane_split,
        pane_commands::pane_verify,
        paste::paste_image,
        remote_files::remote_files_send,
        terminal_colors::set_terminal_colors,
        terminals::tab_close,
        terminals::tab_focus,
        terminals::tab_rename,
        terminals::tab_resize_split,
        terminals::terminal_create,
        stream_commands::terminal_draft,
        stream_commands::terminal_input,
        terminal_resources::terminal_processes,
        stream_commands::terminal_resize,
        terminal_resources::terminal_resources,
        snippets::terminal_type,
    }
    // Transcripts, token totals and runs (transcripts-and-runs.md).
    transcripts {
        deliver_start::deliver_plan,
        deliver_command::deliver_run_command,
        deliver_start::deliver_start,
        deliver_command::deliver_watch,
        deliver_command::sandbox_allow_host,
        transcripts::subagents_unwatch,
        transcripts::subagents_watch,
        transcripts::tokens_unwatch,
        transcripts::tokens_watch,
    }
}

#[cfg(test)]
mod tests;
