//! The `set_source_roots` command; the parser and the lookup are `poimen_core::source_roots`
//! (the server reads the roots too, #1717).

use serde_json::Value;

use crate::home_dir;

pub use poimen_core::source_roots::{SourceRoot, parse};

/// Writes only `sourceRoots` after validating it; the settings watcher emits the change.
#[tauri::command]
pub fn set_source_roots(roots: Value) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        poimen_core::source_roots::set_text(text, &roots)
    })
}

#[cfg(test)]
#[path = "source_roots_tests.rs"]
mod tests;
