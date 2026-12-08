//! Paths typed into the palette: `~`, directory completion and the name of a space.

use std::path::Path;

/// The longest common prefix of `names`.
pub(super) fn common_prefix(names: &[String]) -> String {
    let Some(first) = names.first() else {
        return String::new();
    };
    let mut end = first.len();
    for n in &names[1..] {
        end = end.min(
            first
                .char_indices()
                .zip(n.chars())
                .take_while(|((_, a), b)| a == b)
                .last()
                .map(|((i, a), _)| i + a.len_utf8())
                .unwrap_or(0),
        );
    }
    first[..end].to_owned()
}

/// `~` and `~/…` expanded against `home`.
pub fn expand_home(input: &str, home: Option<&Path>) -> String {
    match (input, home) {
        ("~", Some(h)) => h.display().to_string(),
        (i, Some(h)) if i.starts_with("~/") => format!("{}/{}", h.display(), &i[2..]),
        _ => input.to_owned(),
    }
}

/// Directories matching a typed path, like the app's `list_dirs`: the subdirectories of the typed
/// directory whose name starts with the typed rest (`/a/b` lists the entries of `/a` that start
/// with `b`; `/a/` lists all of `/a`). Hidden ones only show when the rest starts with a dot.
/// Sorted, at most `limit`; empty for a relative path.
pub fn complete_dirs(input: &str, home: Option<&Path>, limit: usize) -> Vec<String> {
    let expanded = expand_home(input, home);
    if !Path::new(&expanded).is_absolute() {
        return Vec::new();
    }
    let Some(slash) = expanded.rfind(['/', std::path::MAIN_SEPARATOR]) else {
        return Vec::new();
    };
    let (parent, prefix) = (&expanded[..=slash], &expanded[slash + 1..]);
    let Ok(read) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut dirs: Vec<String> = read
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with(prefix) && (prefix.starts_with('.') || !n.starts_with('.')))
        .map(|n| format!("{parent}{n}"))
        .collect();
    dirs.sort();
    dirs.truncate(limit);
    dirs
}

/// The name of a space created for `cwd`: its last path segment.
pub fn space_name_of(cwd: &str) -> String {
    Path::new(cwd.trim_end_matches('/'))
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| cwd.to_owned())
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::PathBuf;

    use super::*;

    pub(in super::super) struct Dirs(
        pub(in super::super) PathBuf,
        #[expect(dead_code, reason = "removes the directory on drop")] tempfile::TempDir,
    );
    impl Dirs {
        pub(in super::super) fn new() -> Self {
            let guard = tempfile::tempdir().unwrap();
            let d = guard.path().to_path_buf();
            for sub in ["alpha", "alps", "beta", ".hidden"] {
                std::fs::create_dir_all(d.join(sub)).unwrap();
            }
            std::fs::write(d.join("alfile"), "").unwrap();
            Self(d, guard)
        }
    }

    #[test]
    fn directory_completion_lists_matching_visible_directories_only() {
        let d = Dirs::new();
        let base = d.0.display().to_string();
        assert_eq!(
            complete_dirs(&format!("{base}/al"), None, 10),
            [format!("{base}/alpha"), format!("{base}/alps")]
        );
        assert_eq!(
            complete_dirs(&format!("{base}/"), None, 10),
            [
                format!("{base}/alpha"),
                format!("{base}/alps"),
                format!("{base}/beta")
            ]
        );
        assert_eq!(
            complete_dirs(&format!("{base}/."), None, 10),
            [format!("{base}/.hidden")]
        );
        assert_eq!(complete_dirs(&format!("{base}/"), None, 2).len(), 2);
        assert!(complete_dirs("relative/x", None, 10).is_empty());
        assert!(complete_dirs(&format!("{base}/nope/"), None, 10).is_empty());
    }

    #[test]
    fn home_is_expanded_in_completion_and_in_the_result() {
        let d = Dirs::new();
        let home = d.0.clone();
        assert_eq!(
            complete_dirs("~/be", Some(&home), 10),
            [format!("{}/beta", home.display())]
        );
        assert_eq!(expand_home("~", Some(&home)), home.display().to_string());
        assert_eq!(expand_home("~x", Some(&home)), "~x");
        assert_eq!(expand_home("~/a", None), "~/a");
    }

    #[test]
    fn common_prefix_handles_empty_one_and_diverging_names() {
        let s = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(common_prefix(&[]), "");
        assert_eq!(common_prefix(&s(&["abc"])), "abc");
        assert_eq!(common_prefix(&s(&["abc", "abd", "ab"])), "ab");
        assert_eq!(common_prefix(&s(&["x", "y"])), "");
    }
}
