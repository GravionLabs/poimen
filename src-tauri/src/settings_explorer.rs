//! The `explorer` settings; the loader is `settings::resolve`.

use serde_json::Value;

use super::Settings;

/// `explorer.roots` (non-empty list of absolute or `~` paths) and `explorer.showHidden`; invalid
/// entries warn and keep the default.
pub(super) fn resolve_explorer(value: &Value, s: &mut Settings) {
    let Some(obj) = value.as_object() else {
        s.warnings.push("explorer must be an object".into());
        return;
    };
    match obj.get("roots") {
        None => {}
        Some(Value::Array(items)) => {
            let roots: Option<Vec<String>> = items
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::trim)
                        .filter(|p| is_root_path(p))
                        .map(str::to_owned)
                })
                .collect();
            match roots {
                Some(r) if !r.is_empty() => s.explorer_roots = r,
                _ => s.warnings.push(
                    "explorer.roots must be a non-empty list of absolute paths (or ~); using the home directory"
                        .into(),
                ),
            }
        }
        Some(_) => s
            .warnings
            .push("explorer.roots must be a list; using the home directory".into()),
    }
    match obj.get("showHidden") {
        None => {}
        Some(Value::Bool(b)) => s.explorer_show_hidden = *b,
        Some(_) => s
            .warnings
            .push("explorer.showHidden must be true or false".into()),
    }
}

/// A Windows absolute path: drive letter, colon, separator (`C:\x`, `c:/x`).
pub(super) fn is_windows_absolute(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

/// An explorer root as stored: absolute (`/srv`, `C:\x`, `C:/x`), `~`, or below it (`~/x`, `~\x`).
pub(super) fn is_root_path(path: &str) -> bool {
    path == "~"
        || path.starts_with("~/")
        || path.starts_with("~\\")
        || path.starts_with('/')
        || is_windows_absolute(path)
}

#[cfg(test)]
mod tests {
    use super::super::tilde_path;
    use crate::settings::resolve;
    use std::path::Path;

    fn rows(json: &str) -> crate::settings::Settings {
        resolve(Some(json), || None)
    }

    #[test]
    fn explorer_settings_invalid_warn_and_keep_defaults() {
        for json in [
            r#"{"explorer":{"roots":[]}}"#,
            r#"{"explorer":{"roots":["relative"]}}"#,
            r#"{"explorer":{"roots":"/srv"}}"#,
            r#"{"explorer":"x"}"#,
        ] {
            let s = rows(json);
            assert_eq!(s.explorer_roots, ["~"], "{json}");
            assert_eq!(s.warnings.len(), 1, "{json}");
        }
        assert_eq!(rows(r#"{"explorer":{"showHidden":1}}"#).warnings.len(), 1);
    }

    #[test]
    fn tilde_path_shortens_paths_under_home() {
        let home = Path::new("/Users/me");
        assert_eq!(tilde_path("/Users/me", home), "~");
        assert_eq!(tilde_path("/Users/me/", home), "~");
        assert_eq!(tilde_path("/Users/me/Source/", home), "~/Source");
        assert_eq!(tilde_path("/Users/meow", home), "/Users/meow");
        assert_eq!(tilde_path("/srv/x", home), "/srv/x");
        assert_eq!(tilde_path("~/x", home), "~/x");
    }

    #[test]
    fn tilde_path_shortens_windows_paths_under_home() {
        let home = Path::new(r"C:\Users\me");
        assert_eq!(tilde_path(r"C:\Users\me", home), "~");
        assert_eq!(tilde_path(r"c:\users\ME\", home), "~");
        assert_eq!(tilde_path(r"C:\Users\me\Source\x", home), "~/Source/x");
        assert_eq!(tilde_path("C:/Users/me/Source", home), "~/Source");
        assert_eq!(tilde_path(r"C:\Users\meow", home), r"C:\Users\meow");
        assert_eq!(tilde_path(r"D:\src", home), r"D:\src");
    }
}
