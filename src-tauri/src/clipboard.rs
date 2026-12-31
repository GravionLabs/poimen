//! Text a program in a pane copies with OSC 52 goes to the clipboard of this machine. The app does
//! it, not the webview: `navigator.clipboard` of WebKit wants a click or a key press, and the
//! output of a program is neither.

use std::sync::Mutex;

/// The open clipboard, kept between writes: on Linux the text is served by the process that wrote
/// it, for as long as the handle lives.
#[derive(Default)]
pub struct SystemClipboard(Mutex<Option<arboard::Clipboard>>);

/// Runs `write` on the handle in `slot`, opened first when there is none. A handle that failed is
/// dropped, so the next write opens a new one (the display server may have restarted).
fn write_with<C, E: std::fmt::Display>(
    slot: &mut Option<C>,
    open: impl FnOnce() -> Result<C, E>,
    write: impl FnOnce(&mut C) -> Result<(), E>,
) -> Result<(), String> {
    let mut handle = match slot.take() {
        Some(handle) => handle,
        None => open().map_err(|e| e.to_string())?,
    };
    write(&mut handle).map_err(|e| e.to_string())?;
    *slot = Some(handle);
    Ok(())
}

/// Puts `text` on the clipboard. There is no command that reads it.
#[tauri::command]
pub fn clipboard_write_text(
    clipboard: tauri::State<'_, SystemClipboard>,
    text: String,
) -> Result<(), String> {
    let mut slot = clipboard.0.lock().unwrap_or_else(|e| e.into_inner());
    write_with(&mut slot, arboard::Clipboard::new, |c| c.set_text(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A write to a list instead of the clipboard of the developer.
    fn write(slot: &mut Option<Vec<&'static str>>, text: &'static str) -> Result<(), String> {
        write_with(
            slot,
            || Ok::<_, String>(vec!["opened"]),
            |c| {
                c.push(text);
                Ok(())
            },
        )
    }

    #[test]
    fn the_handle_stays_open_between_writes() {
        let mut slot = None;
        write(&mut slot, "one").unwrap();
        write(&mut slot, "two").unwrap();
        assert_eq!(slot.unwrap(), ["opened", "one", "two"]);
    }

    #[test]
    fn a_failed_write_is_an_error_and_the_next_one_opens_again() {
        let mut slot = Some(vec!["old"]);
        let failed = write_with(&mut slot, || Ok(vec![]), |_| Err("no display"));
        assert_eq!(failed, Err("no display".to_owned()));
        write(&mut slot, "new").unwrap();
        assert_eq!(slot.unwrap(), ["opened", "new"]);
    }

    #[test]
    fn a_clipboard_that_does_not_open_is_an_error() {
        let mut slot: Option<Vec<&str>> = None;
        let failed = write_with(&mut slot, || Err("no clipboard"), |_| Ok(()));
        assert_eq!(failed, Err("no clipboard".to_owned()));
        assert!(slot.is_none());
    }
}
