//! The phone app of poimen (ADR 0037): pairs with a machine through the relay and keeps a Noise
//! session with each paired machine. Platform-neutral: Android and iOS build the same code.

pub mod alerts;
pub mod app;
pub mod background;
pub mod backoff;
pub mod keystore;
pub mod link;
pub mod machine_conn;
pub mod machines;
pub mod pairing;
pub mod relay;
pub mod replay;
pub mod settings;

use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::Value;
use tauri::{Emitter, Manager, State};

use crate::app::{App, MachineData, MachineView, PairOutcome, PairStarted};
use crate::link::Timing;
use crate::machine_conn::CallError;
use crate::settings::{Settings, SettingsFile};

/// The event the views listen to: the machines or their connections changed.
const MACHINES_CHANGED: &str = "machines-changed";
/// The event with a list or an event of one machine (`app::MachineData`).
const MACHINE_DATA: &str = "machine-data";

#[tauri::command]
fn list_machines(app: State<'_, Arc<App>>) -> Vec<MachineView> {
    app.machines()
}

#[tauri::command]
fn machine_data(app: State<'_, Arc<App>>) -> Vec<MachineData> {
    app.machine_data()
}

#[tauri::command]
async fn pair_start(
    app: State<'_, Arc<App>>,
    uri: String,
    device_name: String,
) -> Result<PairStarted, String> {
    app.pair_start(&uri, &device_name).await
}

#[tauri::command]
async fn pair_wait(app: State<'_, Arc<App>>, offer_id: String) -> Result<PairOutcome, String> {
    app.inner().pair_wait(&offer_id).await
}

/// Ends the pairing with the offer `uri` on the phone (`App::pair_cancel`).
#[tauri::command]
fn pair_cancel(app: State<'_, Arc<App>>, uri: String) {
    app.pair_cancel(&uri);
}

/// Removes a paired machine from the phone (`App::remove`); async, so that waiting for a report
/// under way never blocks the main thread.
#[tauri::command]
async fn remove_machine(app: State<'_, Arc<App>>, machine_id: String) -> Result<(), String> {
    app.remove(&machine_id)
}

/// Prompts the agent of a terminal on a machine; rejects with the `CallError` of the machine or
/// the core.
#[tauri::command]
async fn agent_prompt(
    app: State<'_, Arc<App>>,
    machine_id: String,
    terminal_id: String,
    text: String,
) -> Result<Value, CallError> {
    app.agent_prompt(&machine_id, &terminal_id, &text).await
}

/// Answers the open question of an agent with one of its choices.
#[tauri::command]
async fn agent_answer(
    app: State<'_, Arc<App>>,
    machine_id: String,
    terminal_id: String,
    question_id: String,
    choice: String,
) -> Result<Value, CallError> {
    app.agent_answer(&machine_id, &terminal_id, &question_id, &choice)
        .await
}

/// The phone's settings as the settings view shows them.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsView {
    stay_connected: bool,
    /// Whether this platform can stay connected in the background (Android).
    can_stay_connected: bool,
}

fn settings_view(settings: Settings) -> SettingsView {
    SettingsView {
        stay_connected: settings.stay_connected && background::AVAILABLE,
        can_stay_connected: background::AVAILABLE,
    }
}

fn lock_settings(settings: &Mutex<SettingsFile>) -> std::sync::MutexGuard<'_, SettingsFile> {
    settings.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
fn get_settings(settings: State<'_, Mutex<SettingsFile>>) -> SettingsView {
    settings_view(lock_settings(&settings).get())
}

/// Starts or stops staying connected in the background, and keeps the choice once it took.
#[tauri::command]
async fn set_stay_connected(
    settings: State<'_, Mutex<SettingsFile>>,
    on: bool,
) -> Result<SettingsView, String> {
    tauri::async_runtime::spawn_blocking(move || background::set(on))
        .await
        .map_err(|_| "the background service could not be changed".to_owned())??;
    let mut file = lock_settings(&settings);
    let next = Settings { stay_connected: on };
    file.set(next)
        .map_err(|e| format!("the setting could not be saved: {e}"))?;
    Ok(settings_view(next))
}

/// Whether the phone may show notifications: `granted`, `denied`, `prompt` (not asked yet) or
/// `unsupported` (not a phone). With `ask`, the user is asked when it was not decided yet.
#[tauri::command]
async fn notification_permission(app: tauri::AppHandle, ask: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || notifications::permission(&app, ask))
        .await
        .map_err(|_| "the notification permission could not be read".to_owned())?
}

/// The local notifications of the phone through the notification plugin, called by the core only:
/// the webview has no permission of the plugin.
mod notifications {
    use crate::alerts::Alert;

    #[cfg(mobile)]
    pub fn permission(app: &tauri::AppHandle, ask: bool) -> Result<String, String> {
        use tauri::plugin::PermissionState;
        use tauri_plugin_notification::NotificationExt;
        let notification = app.notification();
        let state = if ask {
            notification.request_permission()
        } else {
            notification.permission_state()
        }
        .map_err(|_| "the notification permission could not be read".to_owned())?;
        Ok(match state {
            PermissionState::Granted => "granted",
            PermissionState::Denied => "denied",
            _ => "prompt",
        }
        .to_owned())
    }

    #[cfg(not(mobile))]
    pub fn permission(_app: &tauri::AppHandle, _ask: bool) -> Result<String, String> {
        Ok("unsupported".to_owned())
    }

    /// Shows `alert` on a thread of the blocking pool: the plugin waits for the platform.
    pub fn show(app: &tauri::AppHandle, alert: Alert) {
        #[cfg(mobile)]
        {
            use tauri_plugin_notification::NotificationExt;
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let shown = app
                    .notification()
                    .builder()
                    .id(alert.id)
                    .title(alert.title)
                    .body(alert.body)
                    .auto_cancel()
                    .show();
                if shown.is_err() {
                    eprintln!("poimen: a notification could not be shown");
                }
            });
        }
        #[cfg(not(mobile))]
        let _ = (app, alert);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder
        .plugin(tauri_plugin_barcode_scanner::init())
        .plugin(tauri_plugin_notification::init());
    let builder = keystore::with_platform_plugin(builder);
    let builder = background::with_platform_plugin(builder);
    builder
        .setup(|tauri_app| {
            let data = tauri_app.path().app_data_dir()?;
            let handle = tauri_app.handle().clone();
            let data_handle = handle.clone();
            let alert_handle = handle.clone();
            let settings = SettingsFile::load(&data.join("settings.json"));
            if settings_view(settings.get()).stay_connected {
                // Started while the app opens in the foreground, as Android requires.
                tauri::async_runtime::spawn_blocking(|| {
                    if let Err(e) = background::set(true) {
                        eprintln!("poimen: {e}");
                    }
                });
            }
            tauri_app.manage(Mutex::new(settings));
            let app = App::new(
                &data.join("machines.json"),
                keystore::platform(),
                Timing::default(),
                move || {
                    let _ = handle.emit(MACHINES_CHANGED, ());
                },
                move |data| {
                    let _ = data_handle.emit(MACHINE_DATA, data);
                },
            );
            app.on_alert(move |alert| notifications::show(&alert_handle, alert));
            tauri_app.manage(app.clone());
            tauri::async_runtime::spawn(async move { app.start().await });
            Ok(())
        })
        .on_window_event(|window, event| {
            // The list shows what changes while the app is shown; only a hidden app notifies.
            #[cfg(mobile)]
            {
                let shown = match event {
                    tauri::WindowEvent::Suspended => Some(false),
                    tauri::WindowEvent::Resumed => Some(true),
                    _ => None,
                };
                if let (Some(shown), Some(app)) = (shown, window.try_state::<Arc<App>>()) {
                    app.set_foreground(shown);
                }
            }
            #[cfg(not(mobile))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            list_machines,
            machine_data,
            pair_start,
            pair_wait,
            pair_cancel,
            remove_machine,
            agent_prompt,
            agent_answer,
            get_settings,
            set_stay_connected,
            notification_permission
        ])
        .run(tauri::generate_context!())
        .expect("error while running the poimen phone app");
}
