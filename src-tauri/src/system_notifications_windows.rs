//! The toast of Windows, shown without the notification plugin, which drops the click. Windows
//! calls the handler itself: no thread waits and nothing is stored per notification.

use tauri::{AppHandle, Emitter};
use tauri_winrt_notification::Toast;

/// Shows the toast; a click brings the app to the front and reports `pane` to the frontend.
/// Blocking: `Toast::show` makes COM calls and sleeps.
pub(super) fn show(
    app: AppHandle,
    title: &str,
    body: &str,
    pane: Option<String>,
) -> Result<(), String> {
    let exe = tauri::utils::platform::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("the executable has no directory")?;
    let app_id = super::toast_app_id(dir, &app.config().identifier)
        .unwrap_or(Toast::POWERSHELL_APP_ID)
        .to_owned();
    Toast::new(&app_id)
        .title(title)
        .text1(body)
        // Silent like the plugin's toast: poimen plays its own sounds.
        .sound(None)
        // Runs on a thread of Windows: it must neither block nor panic.
        .on_activated(move |_| {
            crate::deep_link::bring_to_front(&app);
            if let Some(pane) = &pane {
                let _ = app.emit(super::CLICK_EVENT, pane);
            }
            Ok(())
        })
        .show()
        .map_err(|e| e.to_string())
}
