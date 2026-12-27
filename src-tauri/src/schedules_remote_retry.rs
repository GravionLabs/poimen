//! The timer of [`RemoteSchedules::retry_failed`](super::RemoteSchedules::retry_failed).

use std::time::Duration;

use tauri::{AppHandle, Manager};

/// How often the end of a failed start that did not arrive is reported again.
const RETRY_EVERY: Duration = Duration::from_secs(60);

/// Retries the failed starts for as long as the app runs.
pub fn start_retries(handle: &AppHandle) {
    let handle = handle.clone();
    std::thread::spawn(move || {
        let local = poimen_client::Client::default();
        loop {
            std::thread::sleep(RETRY_EVERY);
            handle.state::<super::Shared>().retry_failed(&local);
        }
    });
}
