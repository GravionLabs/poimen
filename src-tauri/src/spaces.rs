//! Creating a space for a directory, and listing directories for path completion. The matching
//! focuses the existing space, else creates one.

use std::path::{Path, PathBuf};

use poimen_core::snapshot::{Snapshot, Space, Terminal};
use serde::Serialize;

/// What a new space gets besides its layout: the environment of its terminals and its linked
/// issue (a task start, #1478).
#[derive(Debug, Clone, Copy, Default)]
pub struct NewSpace<'a> {
    pub env: Option<&'a std::collections::BTreeMap<String, String>>,
    pub issue: Option<&'a poimen_client::protocol::SpaceIssue>,
    /// The lane the new space starts in (#1605); `None` sends no status.
    pub status: Option<&'a str>,
    /// The repositories of a multi-repo task (#1907); empty for any other space.
    pub repos: &'a [poimen_client::protocol::SpaceRepo],
}

impl<'a> NewSpace<'a> {
    /// Borrowed from the arguments of a command.
    pub fn of(
        env: &'a Option<std::collections::BTreeMap<String, String>>,
        issue: &'a Option<poimen_client::protocol::SpaceIssue>,
    ) -> Self {
        Self {
            env: env.as_ref(),
            issue: issue.as_ref(),
            status: None,
            repos: &[],
        }
    }

    /// With the lane the new space starts in.
    pub fn in_lane(self, status: Option<&'a str>) -> Self {
        Self { status, ..self }
    }

    /// With the repositories of a multi-repo task.
    pub fn with_repos(self, repos: &'a [poimen_client::protocol::SpaceRepo]) -> Self {
        Self { repos, ..self }
    }
}

/// What `create_space` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceOutcome {
    pub space_id: String,
    /// False when an existing space for the directory was focused instead.
    pub created: bool,
    /// Why the layout of a new space was not applied (or only partly); empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Whether the `setup` command of the project file was started in a `setup` tab. A setup that
    /// fails to start is a warning; the space stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup_started: bool,
    /// Set instead of creating anything when the project file of the repository is not trusted
    /// yet: the commands to show. `space_id` is empty then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust: Option<crate::trust::TrustRequest>,
}

/// Whether two directories are the same, ignoring trailing slashes (`/` stays `/`).
fn same_dir(a: &str, b: &str) -> bool {
    fn trim(s: &str) -> &str {
        match s.trim_end_matches('/') {
            "" if s.starts_with('/') => "/",
            t => t,
        }
    }
    trim(a) == trim(b)
}

fn terminals_of<'a>(
    space: &'a Space,
    snapshot: &'a Snapshot,
) -> impl Iterator<Item = &'a Terminal> {
    snapshot.terminals_of(&space.space_id)
}

/// The space of `dir`: the first whose own `cwd` is exactly the directory, else the first without
/// an own `cwd` with a terminal exactly in the directory (a terminal in an ancestor or in a
/// subdirectory does not count), else one labelled with the directory name whose own `cwd` (if any)
/// and terminals report no directory other than `dir`. `None` when there is none.
pub fn find_space(dir: &str, snapshot: &Snapshot) -> Option<String> {
    let id = |s: &Space| s.space_id.clone();
    let own_dir = |s: &Space| s.cwd.clone().filter(|d| !d.is_empty());
    // A space of the poimen backend knows its directory even without terminals.
    let by_own_dir = snapshot
        .spaces
        .iter()
        .find(|s| own_dir(s).is_some_and(|d| same_dir(dir, &d)));
    if let Some(s) = by_own_dir {
        return Some(id(s));
    }
    // Where a terminal runs says nothing about a space that has a directory of its own (#2369).
    let by_terminal = snapshot.spaces.iter().find(|s| {
        own_dir(s).is_none()
            && terminals_of(s, snapshot).any(|t| t.dir().is_some_and(|d| same_dir(dir, d)))
    });
    if let Some(s) = by_terminal {
        return Some(id(s));
    }
    let name = Path::new(dir).file_name()?.to_str()?;
    snapshot
        .spaces
        .iter()
        .find(|s| {
            s.label == name
                && s.cwd
                    .as_deref()
                    .is_none_or(|d| d.is_empty() || same_dir(dir, d))
                && terminals_of(s, snapshot).all(|t| t.dir().is_none_or(|d| same_dir(dir, d)))
        })
        .map(id)
}

/// The label of a new space: the wanted one (default: the directory name), or the path relative to
/// `home` (else the full path) when another space already uses it.
pub fn space_label(dir: &str, wanted: &str, home: Option<&Path>, spaces: &[Space]) -> String {
    let wanted = wanted.trim();
    let wanted = if wanted.is_empty() {
        Path::new(dir)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(dir)
    } else {
        wanted
    };
    if !spaces.iter().any(|s| s.label == wanted) {
        return wanted.to_owned();
    }
    home.and_then(|h| Path::new(dir).strip_prefix(h).ok())
        .and_then(|p| p.to_str())
        .filter(|p| !p.is_empty())
        .unwrap_or(dir)
        .to_owned()
}

pub(crate) fn expand_home(input: &str, home: Option<&Path>) -> PathBuf {
    match (input.strip_prefix('~'), home) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            h.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(input),
    }
}

/// Expands a leading `~` and checks that the path is an existing directory.
pub fn resolve_dir(input: &str, home: Option<&Path>) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a directory.".into());
    }
    let path = expand_home(input, home);
    if !path.is_absolute() {
        return Err(format!("{input} is not an absolute path."));
    }
    if !path.is_dir() {
        return Err(format!("{input} is not a directory."));
    }
    let s = path.to_string_lossy().into_owned();
    // Keep a root (`/`, `C:\`) as it is; any other path loses its trailing separators.
    Ok(if path.file_name().is_some() {
        s.trim_end_matches(is_separator).to_owned()
    } else {
        s
    })
}

/// A path separator: `/` everywhere, `\` too on Windows (an ordinary character elsewhere).
fn is_separator(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// Names of the subdirectories of `dir` (symlinks to directories included); empty when `dir` is
/// unreadable. Unsorted.
fn subdir_names(dir: impl AsRef<Path>) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect()
}

/// A directory of the explorer tree.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
}

/// The subdirectories of `path` (a leading `~` expands), sorted by name; hidden ones (leading dot)
/// only with `hidden`. A relative, missing or unreadable `path` has none: no error.
pub fn child_dirs(path: &str, home: Option<&Path>, hidden: bool) -> Vec<DirEntry> {
    let dir = expand_home(path.trim(), home);
    if !dir.is_absolute() {
        return Vec::new();
    }
    let mut names: Vec<String> = subdir_names(&dir)
        .into_iter()
        .filter(|n| hidden || !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
        .into_iter()
        .map(|name| DirEntry {
            path: dir.join(&name).to_string_lossy().into_owned(),
            name,
        })
        .collect()
}

/// Directories matching a typed path: the subdirectories of the typed directory whose name starts
/// with the typed rest (`/a/b` lists `/a` entries starting with `b`; `/a/` lists all of `/a`).
/// Hidden ones only show when the typed rest starts with a dot. Sorted, at most `limit`.
pub fn list_dirs(input: &str, home: Option<&Path>, limit: usize) -> Vec<String> {
    let expanded = expand_home(input, home).to_string_lossy().into_owned();
    // `~/` keeps its trailing separator through the join only when typed; restore it.
    let expanded = if input.ends_with(is_separator) && !expanded.ends_with(is_separator) {
        format!("{expanded}/")
    } else {
        expanded
    };
    if !Path::new(&expanded).is_absolute() {
        return Vec::new();
    }
    let Some(slash) = expanded.rfind(is_separator) else {
        return Vec::new();
    };
    // `parent` keeps its separator, so a root (`/`, `C:\`) works like any directory.
    let (parent, prefix) = (&expanded[..=slash], &expanded[slash + 1..]);
    let mut dirs: Vec<String> = subdir_names(parent)
        .into_iter()
        .filter(|n| n.starts_with(prefix) && (prefix.starts_with('.') || !n.starts_with('.')))
        .map(|n| format!("{parent}{n}"))
        .collect();
    dirs.sort();
    dirs.truncate(limit);
    dirs
}

/// Whether `command` starts one of the agent `harnesses`: its program (first word, without path
/// and `.exe`) is a harness id or the program of a harness command.
pub(crate) fn is_agent_command(command: &str, harnesses: &[crate::harness::Harness]) -> bool {
    fn program(word: &str) -> String {
        let word = word.trim_matches(|c| c == '\'' || c == '"');
        let base = word.rsplit(['/', '\\']).next().unwrap_or(word);
        let lower = base.to_ascii_lowercase();
        lower.strip_suffix(".exe").unwrap_or(&lower).to_owned()
    }
    let Some(first) = command.split_whitespace().next() else {
        return false;
    };
    let wanted = program(first);
    harnesses.iter().any(|h| {
        program(&h.id) == wanted || h.command.first().is_some_and(|c| program(c) == wanted)
    })
}

/// Why rebuilding needs the user's go: every pane of `layout` that starts an agent, and `setup`.
pub(crate) fn consent_reasons(
    layout: Option<&crate::layout::TabLayout>,
    harnesses: &[crate::harness::Harness],
    setup: Option<&str>,
) -> Vec<String> {
    let mut reasons: Vec<String> = layout
        .into_iter()
        .flat_map(|l| l.panes())
        .filter_map(|p| {
            let command = p.command.as_deref()?;
            is_agent_command(command, harnesses)
                .then(|| format!("pane \"{}\" starts an agent: {command}", p.name))
        })
        .collect();
    if let Some(setup) = setup {
        reasons.push(format!("setup runs: {setup}"));
    }
    reasons
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use serde_json::json;

    #[test]
    fn a_space_outcome_names_the_space_by_its_neutral_id() {
        let outcome = SpaceOutcome {
            space_id: "s1".into(),
            created: true,
            warnings: Vec::new(),
            setup_started: false,
            trust: None,
        };
        assert_eq!(
            serde_json::to_value(&outcome).unwrap(),
            json!({ "space_id": "s1", "created": true })
        );
    }

    fn ws(id: &str, label: &str) -> Space {
        Space {
            space_id: id.into(),
            label: label.into(),
            ..Space::default()
        }
    }

    /// `find_space` over a snapshot of `spaces` and `terminals`.
    fn find(dir: &str, spaces: &[Space], terminals: &[Terminal]) -> Option<String> {
        let snapshot = Snapshot {
            spaces: spaces.to_vec(),
            tabs: Vec::new(),
            terminals: terminals.to_vec(),
        };
        find_space(dir, &snapshot)
    }

    fn pane(ws: &str, cwd: &str) -> Terminal {
        Terminal {
            space_id: ws.into(),
            cwd: Some(cwd.into()),
            ..Terminal::default()
        }
    }

    #[test]
    fn a_space_with_a_pane_in_an_ancestor_directory_does_not_match() {
        let workspaces = [ws("w1", "other"), ws("w2", "app")];
        let panes = [pane("w1", "/work"), pane("w2", "/elsewhere")];
        assert_eq!(find("/work/app", &workspaces, &panes), None);
        // Not even through the label: the pane is in another directory.
        let labelled = [ws("w1", "app")];
        assert_eq!(find("/work/app", &labelled, &panes[..1]), None);
    }

    #[test]
    fn an_equal_pane_wins_over_an_ancestor_pane_in_an_earlier_space() {
        let workspaces = [ws("w1", "gravionlabs"), ws("w2", "x")];
        let panes = [
            pane("w1", "/src/gravionlabs"),
            pane("w2", "/src/gravionlabs/app"),
        ];
        assert_eq!(
            find("/src/gravionlabs/app", &workspaces, &panes),
            Some("w2".into())
        );
    }

    #[test]
    fn matches_the_space_with_a_pane_in_the_same_directory() {
        let workspaces = [ws("w1", "other")];
        let panes = [pane("w1", "/work/app/")];
        assert_eq!(find("/work/app", &workspaces, &panes), Some("w1".into()));
    }

    #[test]
    fn a_space_with_panes_only_in_a_subdirectory_does_not_match() {
        let workspaces = [ws("w1", "other")];
        let panes = [pane("w1", "/work/app/src")];
        assert_eq!(find("/work/app", &workspaces, &panes), None);
        // Not even through the label.
        let labelled = [ws("w1", "app")];
        assert_eq!(find("/work/app", &labelled, &panes), None);
    }

    #[test]
    fn prefers_the_foreground_directory_of_a_pane() {
        let workspaces = [ws("w1", "x")];
        let panes = [Terminal {
            foreground_cwd: Some("/work/app".into()),
            ..pane("w1", "/a")
        }];
        assert_eq!(find("/work/app", &workspaces, &panes), Some("w1".into()));
    }

    #[test]
    fn a_sibling_with_the_same_prefix_is_not_inside() {
        let workspaces = [ws("w1", "x")];
        let panes = [pane("w1", "/work/app-two")];
        assert_eq!(find("/work/app", &workspaces, &panes), None);
    }

    #[test]
    fn the_label_fallback_matches_panes_without_a_directory_or_in_dir() {
        let workspaces = [ws("w1", "app")];
        let no_dir = Terminal {
            cwd: None,
            ..pane("w1", "")
        };
        let mixed = [pane("w1", "/work/app"), no_dir];
        assert_eq!(find("/work/app/", &workspaces, &mixed), Some("w1".into()));
    }

    fn ws_in(id: &str, label: &str, cwd: &str) -> Space {
        Space {
            cwd: Some(cwd.into()),
            ..ws(id, label)
        }
    }

    #[test]
    fn matches_a_space_without_panes_by_its_own_directory() {
        // A task space on the poimen backend whose terminals were all closed.
        let workspaces = [ws_in("w1", "#7 Add thing", "/work/app-7/")];
        assert_eq!(find("/work/app-7", &workspaces, &[]), Some("w1".into()));
    }

    #[test]
    fn the_space_directory_matches_the_exact_directory_only() {
        let workspaces = [
            ws_in("w1", "a", "/work"),
            ws_in("w2", "b", "/work/app-7/src"),
            ws_in("w3", "c", "/work/app-70"),
        ];
        assert_eq!(find("/work/app-7", &workspaces, &[]), None);
    }

    #[test]
    fn a_space_directory_wins_over_a_pane_in_the_directory() {
        let workspaces = [ws("w1", "b"), ws_in("w2", "a", "/work/app")];
        let panes = [pane("w1", "/work/app"), pane("w2", "/elsewhere")];
        assert_eq!(find("/work/app", &workspaces, &panes), Some("w2".into()));
    }

    #[test]
    fn a_pane_of_a_space_with_another_directory_does_not_match() {
        // #2369: a terminal of a space in a parent directory runs in a subdirectory.
        let workspaces = [ws_in("w1", "gravionlabs", "/src/gravionlabs")];
        let panes = [
            pane("w1", "/src/gravionlabs"),
            pane("w1", "/src/gravionlabs/nixe"),
        ];
        assert_eq!(find("/src/gravionlabs/nixe", &workspaces, &panes), None);
    }

    #[test]
    fn a_pane_of_a_space_with_an_empty_directory_matches() {
        let workspaces = [ws_in("w1", "x", "")];
        let panes = [pane("w1", "/work/app")];
        assert_eq!(find("/work/app", &workspaces, &panes), Some("w1".into()));
    }

    #[test]
    fn the_label_fallback_skips_a_space_in_another_directory() {
        let workspaces = [ws_in("w1", "app-7", "/other/app-7")];
        assert_eq!(find("/work/app-7", &workspaces, &[]), None);
    }

    #[test]
    fn the_label_fallback_accepts_a_space_with_an_empty_directory() {
        let workspaces = [ws_in("w1", "app-7", "")];
        assert_eq!(find("/work/app-7", &workspaces, &[]), Some("w1".into()));
    }

    #[test]
    fn a_space_directory_wins_over_the_label_fallback() {
        let workspaces = [ws("w1", "app"), ws_in("w2", "#7 x", "/work/app")];
        assert_eq!(find("/work/app", &workspaces, &[]), Some("w2".into()));
    }

    #[test]
    fn falls_back_to_the_label_unless_panes_are_elsewhere() {
        let workspaces = [ws("w1", "app")];
        let elsewhere = [pane("w1", "/other/app")];
        assert_eq!(find("/work/app", &workspaces, &elsewhere), None);
        assert_eq!(find("/work/app", &workspaces, &[]), Some("w1".into()));
    }

    #[test]
    fn label_defaults_to_the_directory_name_and_falls_back_when_taken() {
        let workspaces = [ws("w1", "app")];
        let home = Path::new("/home/u");
        assert_eq!(space_label("/work/lib", "", Some(home), &workspaces), "lib");
        assert_eq!(
            space_label("/home/u/work/app", "app", Some(home), &workspaces),
            "work/app"
        );
        assert_eq!(
            space_label("/opt/app", "app", Some(home), &workspaces),
            "/opt/app"
        );
        assert_eq!(
            space_label("/work/app", " custom ", Some(home), &workspaces),
            "custom"
        );
    }

    #[test]
    fn resolve_dir_checks_the_directory() {
        let dir = std::env::temp_dir()
            .to_string_lossy()
            .trim_end_matches('/')
            .to_owned();
        assert_eq!(resolve_dir(&format!("{dir}/"), None), Ok(dir.clone()));
        assert!(resolve_dir("", None).is_err());
        assert!(resolve_dir("relative/x", None).is_err());
        assert!(
            resolve_dir("/definitely/not/here", None)
                .unwrap_err()
                .contains("not a directory")
        );
    }

    #[test]
    fn child_dirs_lists_sorted_directories_only_and_hides_dotted_ones() {
        let dir = TestDir::new("poimen-explorer-");
        for d in ["beta", "Alpha", ".hidden"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("file.txt"), "x").unwrap();
        let base = dir.to_string_lossy().into_owned();
        let names = |hidden| -> Vec<String> {
            child_dirs(&base, None, hidden)
                .into_iter()
                .map(|e| e.name)
                .collect()
        };
        assert_eq!(names(false), ["Alpha", "beta"]);
        assert_eq!(names(true), [".hidden", "Alpha", "beta"]);
        assert_eq!(
            child_dirs(&base, None, false)[0].path,
            format!("{base}/Alpha")
        );
    }

    #[test]
    fn child_dirs_expands_home_and_tolerates_bad_paths() {
        let dir = TestDir::new("poimen-explorer-home-");
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        let listed = child_dirs("~", Some(&dir), false);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "proj");
        assert!(child_dirs("/nonexistent/poimen", None, false).is_empty());
        assert!(child_dirs("relative", None, false).is_empty());
        assert!(child_dirs("", None, false).is_empty());
    }

    #[test]
    fn list_dirs_filters_by_prefix_and_hides_dotted_ones() {
        let root = TestDir::new("poimen-dirs-");
        for d in ["alpha", "alps", "beta", ".hidden"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("alfile"), "").unwrap();
        let base = root.to_string_lossy().into_owned();
        let names = |input: &str| -> Vec<String> {
            list_dirs(input, None, 10)
                .iter()
                .map(|p| {
                    Path::new(p)
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        };
        assert_eq!(names(&format!("{base}/al")), ["alpha", "alps"]);
        assert_eq!(names(&format!("{base}/")), ["alpha", "alps", "beta"]);
        assert_eq!(names(&format!("{base}/.")), [".hidden"]);
        assert_eq!(list_dirs(&format!("{base}/"), None, 2).len(), 2);
        assert!(list_dirs("relative", None, 10).is_empty());
        // A root lists like any directory, and a trailing separator is not kept by `resolve_dir`.
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            resolve_dir(&format!("{base}{sep}"), None).as_deref(),
            Ok(base.as_str())
        );
        let root_dir = Path::new(&base).ancestors().last().unwrap();
        assert_eq!(
            resolve_dir(&root_dir.to_string_lossy(), None),
            Ok(root_dir.to_string_lossy().into_owned())
        );
        assert!(!list_dirs(&root_dir.to_string_lossy(), None, 5).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
