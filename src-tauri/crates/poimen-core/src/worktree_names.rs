//! Directory names and commands of task worktrees on Windows (ADR 0035): names poimen builds from
//! a placeholder or a branch follow the rules of the file system, the branch itself never changes.

use crate::tasks::{TaskVars, expand, shell_quote};

/// Device names Windows refuses as a file name, with any extension and in any case.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|device| {
            stem.strip_prefix(device)
                .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
        })
}

/// `name` as one directory name Windows allows: the characters it refuses and trailing dots and
/// spaces become `-`, and a device name gets one after its stem (`nul.x` is `nul-.x`).
pub(crate) fn windows_dir_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\<>:\"|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let kept = out.trim_end_matches(['.', ' ']).len();
    let replaced = out.len() - kept;
    out.truncate(kept);
    out.push_str(&"-".repeat(replaced));
    if is_reserved(&out) {
        let stem = out.find('.').unwrap_or(out.len());
        out.insert(stem, '-');
    }
    out
}

/// `name` as a directory name of this platform: [`windows_dir_name`] when `windows`.
pub(crate) fn dir_name(name: String, windows: bool) -> String {
    if windows {
        windows_dir_name(&name)
    } else {
        name
    }
}

/// The path template `template` with its placeholders filled in. On Windows every directory with
/// a placeholder gets a name Windows allows; the directories the user wrote out (a drive, `..`)
/// stay as they are, and a `/` in the template or a value is a separator.
pub(crate) fn expand_dir(template: &str, vars: &TaskVars, windows: bool) -> String {
    if !windows {
        return expand(template, vars, false);
    }
    template
        .split_inclusive(['/', '\\'])
        .map(|part| {
            if !part.contains('{') {
                return part.to_owned();
            }
            let name = part.trim_end_matches(['/', '\\']);
            let dirs: Vec<String> = expand(name, vars, false)
                .split('/')
                .map(windows_dir_name)
                .collect();
            dirs.join("/") + &part[name.len()..]
        })
        .collect()
}

/// The command that removes the worktree at `path` and its branch by hand; on Windows one that
/// runs in PowerShell 5.1 too (no `&&`).
pub(crate) fn manual_command(path: &str, branch: &str, windows: bool) -> String {
    if windows {
        let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
        return format!(
            "git worktree remove {}; if ($?) {{ git branch -d {} }}",
            quote(path),
            quote(branch)
        );
    }
    format!(
        "git worktree remove {} && git branch -d {}",
        shell_quote(path),
        shell_quote(branch)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_windows_refuses_is_replaced() {
        for (name, expected) in [
            ("feat-7-x", "feat-7-x"),
            (r#"a<b>c:d"e|f?g*h"#, "a-b-c-d-e-f-g-h"),
            ("tab\there", "tab-here"),
            ("ends.", "ends-"),
            ("ends. .", "ends---"),
            ("..", "--"),
            ("", ""),
            ("CON", "CON-"),
            ("nul.txt", "nul-.txt"),
            ("com1", "com1-"),
            ("Lpt9.a.b", "Lpt9-.a.b"),
            // Only the exact device names.
            ("console", "console"),
            ("com10", "com10"),
            ("my-nul", "my-nul"),
            ("käse", "käse"),
        ] {
            assert_eq!(windows_dir_name(name), expected, "{name:?}");
        }
    }

    #[test]
    fn a_placeholder_is_replaced_and_what_the_user_wrote_stays() {
        let vars = TaskVars::new(7, "why: is it *so*?", "", "aux");
        let on = |template: &str| expand_dir(template, &vars, true);
        assert_eq!(on("../{repo}-{nr}"), "../aux-7");
        assert_eq!(on(r"..\{repo}"), r"..\aux-");
        assert_eq!(on(r"D:\wt\{title}\x"), r"D:\wt\why- is it -so--\x");
        assert_eq!(on("D:/wt."), "D:/wt.");
        assert_eq!(
            expand_dir("../{repo}/{title}", &vars, false),
            "../aux/why: is it *so*?",
            "elsewhere the names stay"
        );
    }

    #[test]
    fn a_slash_in_a_value_separates_directories() {
        let vars = TaskVars::new(7, "con/b.", "", "app");
        assert_eq!(expand_dir("w/{title}", &vars, true), "w/con-/b-");
    }

    #[test]
    fn the_manual_command_is_for_the_shell_of_the_platform() {
        assert_eq!(
            manual_command("/w/it's", "feat/7-x", false),
            r"git worktree remove '/w/it'\''s' && git branch -d 'feat/7-x'"
        );
        assert_eq!(
            manual_command(r"C:\w\it's", "feat/7-x", true),
            r"git worktree remove 'C:\w\it''s'; if ($?) { git branch -d 'feat/7-x' }"
        );
    }
}
