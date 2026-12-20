//! Staying connected in the background (owner decision 2026-12-19): on Android a foreground
//! service with an ongoing notification keeps the app's process, and with it the connections,
//! while the user allows it; the Kotlin class `ConnectionService` in `gen/android`, started and
//! stopped by `BackgroundPlugin`. It stops with the app's task, never starts without the app and
//! survives no reboot (no background persistence). iOS has no such service: the app notifies while
//! it is active or in its background time.

/// Whether this platform can keep the connections in the background.
pub const AVAILABLE: bool = cfg!(target_os = "android");

/// Registers the platform's plugin, if it has one.
pub fn with_platform_plugin(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init());
    builder
}

/// Starts or stops the service; nothing where the platform has none.
pub fn set(on: bool) -> Result<(), String> {
    #[cfg(target_os = "android")]
    return android::set(on);
    #[cfg(not(target_os = "android"))]
    {
        let _ = on;
        Ok(())
    }
}

#[cfg(target_os = "android")]
mod android {
    use std::sync::OnceLock;

    use serde_json::Value;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};

    static HANDLE: OnceLock<PluginHandle<tauri::Wry>> = OnceLock::new();

    /// The app-internal plugin of the service; the webview's calls are refused, the core starts
    /// and stops it.
    pub fn init() -> TauriPlugin<tauri::Wry> {
        Builder::new("background")
            .invoke_handler(|invoke| {
                invoke
                    .resolver
                    .reject("the background service has no commands for the webview");
                true
            })
            .setup(|_app, api| {
                match api
                    .register_android_plugin("dev.gravionlabs.poimen.mobile", "BackgroundPlugin")
                {
                    Ok(handle) => {
                        let _ = HANDLE.set(handle);
                    }
                    Err(_) => eprintln!("poimen: the background plugin is not registered"),
                }
                Ok(())
            })
            .build()
    }

    pub fn set(on: bool) -> Result<(), String> {
        let handle = HANDLE
            .get()
            .ok_or("the background service is not available")?;
        handle
            .run_mobile_plugin::<Value>(if on { "start" } else { "stop" }, Value::Null)
            .map(drop)
            .map_err(|_| "the background service could not be changed".to_owned())
    }
}
