//! The phone app of poimen (ADR 0037): pairs with a machine through the relay and keeps a Noise
//! session with each paired machine. Platform-neutral: Android and iOS build the same code.

pub mod app;
pub mod backoff;
pub mod keystore;
pub mod link;
pub mod machines;
pub mod pairing;
pub mod relay;

use std::sync::Arc;

use tauri::{Emitter, Manager, State};

use crate::app::{App, MachineView, PairOutcome, PairStarted};
use crate::keystore::MemoryKeyStore;
use crate::link::Timing;

/// The event the views listen to: the machines or their connections changed.
const MACHINES_CHANGED: &str = "machines-changed";

#[tauri::command]
fn list_machines(app: State<'_, Arc<App>>) -> Vec<MachineView> {
    app.machines()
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .setup(|tauri_app| {
            let data = tauri_app.path().app_data_dir()?;
            let handle = tauri_app.handle().clone();
            let app = App::new(
                &data.join("machines.json"),
                // The key store of the platform replaces it with #2267.
                Arc::new(MemoryKeyStore::default()),
                Timing::default(),
                move || {
                    let _ = handle.emit(MACHINES_CHANGED, ());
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
            pair_start,
            pair_wait
        ])
        .run(tauri::generate_context!())
        .expect("error while running the poimen phone app");
}
