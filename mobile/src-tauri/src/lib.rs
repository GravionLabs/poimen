//! The phone app of poimen (ADR 0037): pairs with a machine through the relay and keeps a Noise
//! session with each paired machine. Platform-neutral: Android and iOS build the same code.

pub mod app;
pub mod backoff;
pub mod keystore;
pub mod link;
pub mod machine_conn;
pub mod machines;
pub mod pairing;
pub mod relay;
pub mod replay;

use std::sync::Arc;

use serde_json::Value;
use tauri::{Emitter, Manager, State};

use crate::app::{App, MachineData, MachineView, PairOutcome, PairStarted};
use crate::keystore::MemoryKeyStore;
use crate::link::Timing;
use crate::machine_conn::CallError;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .setup(|tauri_app| {
            let data = tauri_app.path().app_data_dir()?;
            let handle = tauri_app.handle().clone();
            let data_handle = handle.clone();
            let app = App::new(
                &data.join("machines.json"),
                // The key store of the platform replaces it with #2267.
                Arc::new(MemoryKeyStore::default()),
                Timing::default(),
                move || {
                    let _ = handle.emit(MACHINES_CHANGED, ());
                },
                move |data| {
                    let _ = data_handle.emit(MACHINE_DATA, data);
                },
            );
            tauri_app.manage(app.clone());
            tauri::async_runtime::spawn(async move {
                if let Err(e) = app.start() {
                    eprintln!("poimen: the device key could not be made: {e}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_machines,
            machine_data,
            pair_start,
            pair_wait,
            agent_prompt,
            agent_answer
        ])
        .run(tauri::generate_context!())
        .expect("error while running the poimen phone app");
}
