use poimen_core::{agent_actions, git, github, gui_path, harness, tasks, templates, trust};
mod accounts;
mod agent_grants;
mod agent_scripts_bin;
mod agent_session;
mod agent_settings;
mod app_menu;
mod azure_pull_list;
mod azure_pulls;
mod azure_work_items;
mod backend;
#[cfg(test)]
mod backend_fake;
mod bots;
mod changes;
mod changes_class;
mod changes_content;
mod changes_files;
mod changes_git;
mod changes_guide;
mod changes_op;
mod changes_stack;
mod clipboard;
mod commands;
mod commit_message;
mod deep_link;
mod deliver;
mod deliver_command;
mod deliver_start;
mod devices;
mod editor;
mod file_ops;
mod file_preview;
mod file_write;
mod files;
mod gh_aw_cloud;
mod git_sync;
mod github_aw_runs;
mod github_branches;
mod github_issues;
mod github_issues_mirror;
mod github_milestones;
mod github_pulls;
mod github_pulls_merge;
mod home;
mod hooks;
mod layout;
mod layout_file;
mod limits;
mod machines;
mod navigation;
mod notify_settings;
mod pane_commands;
mod paste;
mod poimen_backend;
mod poimen_server;
mod pr_watch;
mod project;
mod project_edit;
mod pull_request;
mod pull_stack;
mod quit;
mod release_notes;
mod remote_awake;
mod remote_files;
mod remote_runs;
mod remote_source;
mod remote_transcripts;
mod repo_groups;
mod repo_roots_commands;
mod review_threads;
mod sandbox_install;
mod sandbox_sources;
mod schedules;
mod schemes;
mod scripts;
mod server_auto_restart;
mod server_install;
mod server_paths;
mod server_recovery;
mod settings;
mod settings_sound_parse;
mod settings_transfer;
mod settings_write;
mod setup_checks;
#[cfg(test)]
#[path = "../test-support/shipped_features.rs"]
mod shipped_features;
mod skill_stubs;
mod snippets;
mod source_roots;
mod space_create;
mod space_status;
mod spaces;
mod stream_commands;
mod system_notifications;
mod task_start;
mod terminal_colors;
mod terminal_resources;
#[cfg(test)]
mod test_dir;
#[cfg(test)]
#[path = "../test-support/test_env.rs"]
mod test_env;
#[cfg(test)]
#[path = "../test-support/test_tmpdir.rs"]
mod test_tmpdir;
mod updater;
mod watches;
mod worktree;
mod worktree_commands;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{Emitter, Manager};

use app_menu::build_menu;
use backend::Backend;
use watches::{SubagentWatch, TokenWatch};

/// The backend the commands talk to (poimen-server).
type Shared = std::sync::Arc<dyn Backend>;

/// Serializes every start, restart and stop of the server.
#[derive(Default)]
struct StartLock(std::sync::Arc<Mutex<()>>);

/// The running watches of deliver loop status files by repository root.
#[derive(Default)]
struct DeliverWatch(Mutex<deliver::Watches>);

/// Runs `f` against the backend off the main thread; shared by the commands below.
async fn on_backend<T: Send + 'static>(
    backend: &Shared,
    f: impl FnOnce(&dyn Backend) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let backend = backend.clone();
    tauri::async_runtime::spawn_blocking(move || f(backend.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

/// Runs `f` on the backend `id` addresses (#693): the machine of a qualified id (`<machine>::<id>`),
/// else the local one, with the id on that backend. An offline machine fails; the local backend is
/// never the fallback for a machine's id.
async fn on_routed<T: Send + 'static>(
    local: &Shared,
    machines: &SharedMachines,
    id: &str,
    f: impl FnOnce(&dyn Backend, &str) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let routed = machines.route(local, id)?;
    on_backend(&routed.backend, move |b| f(b, &routed.id)).await
}

type GithubClient = std::sync::Arc<github::Client<github::SystemRunner>>;

/// The audits of finished gh-aw runs (ADR 0038), one cache per app.
type AwDetails = std::sync::Arc<poimen_core::gh_aw_runs::Details>;

/// The `az` client of Azure DevOps (ADR 0030): one per app, so its 30 s cache is shared.
type AzureClient =
    std::sync::Arc<poimen_core::azure_devops::Client<poimen_core::azure_devops::SystemRunner>>;

type SharedMachines = std::sync::Arc<machines::Machines>;

/// The native window title: `Poimen`, `Poimen RC` on rc.
fn window_title(channel: poimen_client::protocol::Channel) -> String {
    match channel {
        poimen_client::protocol::Channel::Stable => "Poimen".into(),
        poimen_client::protocol::Channel::Rc => "Poimen RC".into(),
    }
}

/// The user's home directory: `HOME` on Unix, the profile (`%USERPROFILE%`) on Windows, where a
/// GUI app has no `HOME`.
fn home_dir() -> Option<PathBuf> {
    std::env::home_dir().filter(|h| !h.as_os_str().is_empty())
}

/// The settings of the user for code that does not get the home directory as an argument yet;
/// the defaults without one.
fn user_settings() -> settings::Settings {
    home_dir().map(|h| settings::load(&h)).unwrap_or_default()
}

/// The backend of this run: poimen-server.
fn make_backend() -> Shared {
    std::sync::Arc::new(poimen_backend::PoimenBackend::new(
        poimen_client::Client::default(),
    ))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let backend = make_backend();
    let home = home::Home::new(home_dir());

    let builder = tauri::Builder::default().manage(deep_link::restart_env());
    // The first plugin, so a second start ends before it does anything. A debug build stays out of
    // it and runs beside the installed app.
    #[cfg(any(windows, target_os = "linux"))]
    let builder = if cfg!(debug_assertions) {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            deep_link::bring_to_front(app);
        }))
    };
    let builder = builder
        .plugin(navigation::guard())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init());
    // An rc build never updates itself (no updater artifacts, no endpoint in tauri.rc.conf.json),
    // nor does a build with `POIMEN_UPDATES=off`.
    let builder = if updater::enabled_here() {
        builder.plugin(tauri_plugin_updater::Builder::new().build())
    } else {
        builder
    };
    builder
        .manage(backend.clone())
        .manage::<GithubClient>(std::sync::Arc::new(github::Client::system(
            home.dir()
                .map(|h| {
                    poimen_core::settings::config_dir(h)
                        .join("cache")
                        .join("github")
                })
                .unwrap_or_else(|| {
                    std::env::temp_dir()
                        .join(poimen_client::protocol::CHANNEL.named("poimen-github"))
                }),
        )))
        .manage::<AwDetails>(std::sync::Arc::new(poimen_core::gh_aw_runs::Details::new(
            home.dir()
                .map(|h| {
                    poimen_core::settings::config_dir(h)
                        .join("cache")
                        .join("gh-aw-runs")
                })
                .unwrap_or_else(|| {
                    std::env::temp_dir()
                        .join(poimen_client::protocol::CHANNEL.named("poimen-gh-aw-runs"))
                }),
        )))
        .manage::<AzureClient>(std::sync::Arc::new(
            poimen_core::azure_devops::Client::system(),
        ))
        .manage(home.clone())
        .manage(SubagentWatch::default())
        .manage(TokenWatch::default())
        .manage(DeliverWatch::default())
        .manage(file_preview::Watches::default())
        .manage(files::Watches::default())
        .manage(clipboard::SystemClipboard::default())
        .manage(quit::Unsaved::default())
        .manage(deep_link::PendingLink::default())
        .on_window_event(quit::on_window_event)
        .manage(scripts::Watches::default())
        .manage(StartLock::default())
        .manage(terminal_colors::TerminalColors::default())
        .manage(SharedMachines::default())
        .manage(std::sync::Arc::new(server_install::Pending::default()))
        .manage(std::sync::Arc::new(sandbox_install::Pending::default()))
        .manage(std::sync::Arc::new(machines::RemoteStreams::default()))
        .manage(std::sync::Arc::new(remote_runs::RemoteRuns::default()))
        .manage(std::sync::Arc::new(remote_awake::RemoteAwake::default()))
        .manage(schedules::remote::shared())
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title(&window_title(poimen_client::protocol::CHANNEL));
            }
            let shortcuts = home
                .dir()
                .map(|h| settings::load(h).shortcuts)
                .unwrap_or_else(settings::default_shortcuts);
            deep_link::start(&handle);
            app.set_menu(build_menu(&handle, &shortcuts)?)?;
            app.on_menu_event(|app, event| {
                if !quit::on_menu(app, &event.id().0) {
                    let _ = app.emit("menu", event.id().0.clone());
                }
            });
            if let Some(home) = home.dir().map(PathBuf::from) {
                let handle = handle.clone();
                std::thread::spawn(move || {
                    schemes::watch(&home, std::time::Duration::from_secs(1), |s| {
                        let _ = handle.emit("color-schemes", s);
                    });
                });
            }
            if let Some(home) = home.dir().map(PathBuf::from) {
                let handle = handle.clone();
                let machines = machines::wake::start(app.state::<SharedMachines>().inner().clone());
                let loaded = settings::load(&home);
                backend.set_claude_classic_renderer(loaded.claude_classic_renderer);
                let watch_backend = backend.clone();
                commands::machines::sync_machines(&machines, &loaded.machines, &handle);
                std::thread::spawn(move || {
                    settings::watch(&home, std::time::Duration::from_secs(1), |s| {
                        let _ = handle.emit("settings", s);
                        watch_backend.set_claude_classic_renderer(s.claude_classic_renderer);
                        commands::machines::sync_machines(&machines, &s.machines, &handle);
                        // Menu items carry the accelerators; rebuild them on the main thread.
                        let (app, shortcuts) = (handle.clone(), s.shortcuts.clone());
                        let _ = handle.run_on_main_thread(move || {
                            if let Ok(menu) = build_menu(&app, &shortcuts) {
                                let _ = app.set_menu(menu);
                            }
                        });
                    });
                });
            }
            schedules::remote::start_retries(&handle);
            std::thread::spawn(move || {
                backend.watch(&|event| {
                    schedules::remote::on_local_event(&handle, event);
                    let _ = handle.emit("backend", event);
                });
            });
            Ok(())
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(quit::on_run_event);
}

#[cfg(test)]
#[path = "watches_tests.rs"]
mod subagent_watches_tests;

#[cfg(test)]
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn the_app_package_is_poimen_app_and_the_identity_is_unchanged() {
        let cargo: toml::Value = toml::from_str(include_str!("../Cargo.toml")).unwrap();
        assert_eq!(cargo["package"]["name"].as_str(), Some("poimen-app"));
        assert_eq!(cargo["package"]["default-run"].as_str(), Some("poimen-app"));
        assert_eq!(cargo["lib"]["name"].as_str(), Some("poimen_lib"));
        let base: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(base["productName"], "poimen");
        assert_eq!(base["identifier"], "dev.gravionlabs.poimen");
    }

    #[test]
    fn the_rc_overlay_installs_beside_the_stable_app_without_updates() {
        use poimen_client::protocol::Channel;
        let base: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let bundle: Value =
            serde_json::from_str(include_str!("../tauri.bundle.conf.json")).unwrap();
        let rc: Value = serde_json::from_str(include_str!("../tauri.rc.conf.json")).unwrap();
        assert_eq!(rc["identifier"], "dev.gravionlabs.poimen.rc");
        assert_ne!(rc["identifier"], base["identifier"]);
        assert_eq!(rc["productName"], "Poimen RC");
        assert_eq!(rc["productName"], window_title(Channel::Rc));
        // Its own binary (Linux: /usr/bin/poimen-rc next to /usr/bin/poimen).
        assert_eq!(rc["mainBinaryName"], "poimen-rc");
        assert_eq!(rc["bundle"]["createUpdaterArtifacts"], false);
        assert_eq!(rc["plugins"]["updater"]["endpoints"], json!([]));
        // The sidecars are the names the app of each channel looks for beside itself: the server,
        // its PTY host, the console (`poimen-cli-rc` on rc) and the agent-scripts runner (#1316).
        for (config, channel, cli) in [
            (&bundle, Channel::Stable, "poimen"),
            (&rc, Channel::Rc, "poimen-cli-rc"),
        ] {
            let names = [
                channel.server_program(false),
                channel.host_program(false),
                cli.to_owned(),
                poimen_core::script_runner::beside_name(false, channel),
            ];
            let names: Vec<_> = names.iter().map(|n| format!("binaries/{n}")).collect();
            assert_eq!(config["bundle"]["externalBin"], json!(names));
        }
    }

    #[test]
    fn the_window_title_names_the_rc_channel() {
        use poimen_client::protocol::Channel;
        assert_eq!(window_title(Channel::Stable), "Poimen");
        assert_eq!(window_title(Channel::Rc), "Poimen RC");
        let base: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            base["app"]["windows"][0]["title"],
            window_title(Channel::Stable)
        );
    }
}
