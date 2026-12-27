//! A repository below its source root, else under `reposDir` (ADR 0008 and 0030, `repo.ensure` of
//! `poimen-server`): cloned with `gh repo clone` when its path is absent, fetched when the path holds a clone of it, and an
//! error naming the path otherwise. A clone never goes into an existing directory, and nothing is
//! written into a directory that is not a clone of that repository.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Serialize;
use serde_json::Value;

use crate::github::{Output, parse_remote};
use crate::gui_path;
use crate::source_roots::{self, SourceRoot};

/// Where a repository goes when the user config sets no `reposDir`.
pub const DEFAULT_REPOS_DIR: &str = "~/Source/{owner}/{repo}";

/// Runs `gh`; faked in tests, so no test needs the network.
pub trait Gh: Send + Sync {
    /// Runs `gh` with `args`. `ErrorKind::NotFound` means `gh` is not installed.
    fn run(&self, args: &[String]) -> io::Result<Output>;
}

/// The real `gh` on the login-shell `PATH`, without a time limit (a clone may take long) and
/// without prompts.
pub struct SystemGh;

impl Gh for SystemGh {
    fn run(&self, args: &[String]) -> io::Result<Output> {
        let path = gui_path::child_path();
        let program = gui_path::resolve_program("gh", &path)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "gh not found"))?;
        let out = gui_path::command(program)
            .args(args)
            .env("PATH", &path)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .output()?;
        Ok(Output {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// What `ensure` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ensured {
    pub path: String,
    /// `true` when the repository was cloned, `false` when an existing clone was fetched.
    pub cloned: bool,
}

/// Why `ensure` did nothing or failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnsureError {
    /// `owner`, `repo` or `reposDir` cannot name a path.
    Invalid(String),
    /// The path exists and is not a clone of the repository; nothing was written.
    Occupied(String),
    /// `gh repo clone` or `git fetch` failed.
    Failed(String),
}

impl std::fmt::Display for EnsureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(m) | Self::Occupied(m) | Self::Failed(m) => f.write_str(m),
        }
    }
}

/// `reposDir` of the user config: a non-empty string, else [`DEFAULT_REPOS_DIR`].
pub fn repos_dir(config: &Value) -> String {
    match config.get("reposDir") {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_owned(),
        _ => DEFAULT_REPOS_DIR.to_owned(),
    }
}

/// `reposDir` of `~/.config/poimen/config.json` under `home`; a missing or invalid file gives the
/// default.
pub fn user_repos_dir(home: Option<&Path>) -> String {
    let config = home
        .and_then(|h| std::fs::read_to_string(crate::settings::config_path(h)).ok())
        .and_then(|t| crate::jsonc::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    repos_dir(&config)
}

/// A GitHub owner or repository name: letters, digits, `-`, `_` and `.`, not `.` or `..`.
fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The path of `owner/repo`: `template` with `{owner}` and `{repo}` filled in and a leading `~`
/// replaced by `home`. The result must be absolute.
pub fn target(
    template: &str,
    home: Option<&Path>,
    owner: &str,
    repo: &str,
) -> Result<PathBuf, EnsureError> {
    if !valid_name(owner) || !valid_name(repo) {
        return Err(EnsureError::Invalid(format!(
            "{owner:?}/{repo:?} is not a GitHub repository name"
        )));
    }
    let expanded = template.replace("{owner}", owner).replace("{repo}", repo);
    let path = if expanded == "~" {
        home_or_err(home)?
    } else if let Some(rest) = expanded
        .strip_prefix("~/")
        .or_else(|| expanded.strip_prefix("~\\"))
    {
        home_or_err(home)?.join(rest)
    } else {
        PathBuf::from(&expanded)
    };
    if !path.is_absolute() {
        return Err(EnsureError::Invalid(format!(
            "reposDir {template:?} must be an absolute path or start with ~"
        )));
    }
    // Rebuilt from its components, so a template written with `/` gets the platform's
    // separator: on Windows `~/Source/o/r` must not become `C:\Users\me\Source/o/r`.
    Ok(path.components().collect())
}

/// Where `owner/repo` goes below a GitHub source root of `owner`: `<root>/<repo>` (ADR 0030); the
/// first root of the owner wins. `None` when no root matches.
pub fn root_target(
    roots: &[SourceRoot],
    home: Option<&Path>,
    owner: &str,
    repo: &str,
) -> Option<PathBuf> {
    if !valid_name(owner) || !valid_name(repo) {
        return None;
    }
    let root = roots.iter().find(|r| {
        r.provider == "github"
            && r.url
                .rsplit('/')
                .next()
                .is_some_and(|o| o.eq_ignore_ascii_case(owner))
    })?;
    let dir = source_roots::root_dir(root, home);
    dir.is_absolute().then(|| dir.join(repo))
}

/// The paths `owner/repo` may be at, in the order they are tried: below its source root when one
/// matches, then under `reposDir`.
fn candidates(
    home: Option<&Path>,
    template: &str,
    roots: &[SourceRoot],
    owner: &str,
    repo: &str,
) -> Result<Vec<PathBuf>, EnsureError> {
    let under_template = target(template, home, owner, repo)?;
    let mut paths: Vec<PathBuf> = root_target(roots, home, owner, repo).into_iter().collect();
    if !paths.contains(&under_template) {
        paths.push(under_template);
    }
    Ok(paths)
}

/// Where `ensure` would clone `owner/repo`: the first path it may be at. Only computed.
pub fn expected(
    home: Option<&Path>,
    template: &str,
    roots: &[SourceRoot],
    owner: &str,
    repo: &str,
) -> Result<PathBuf, EnsureError> {
    Ok(candidates(home, template, roots, owner, repo)?.remove(0))
}

fn home_or_err(home: Option<&Path>) -> Result<PathBuf, EnsureError> {
    home.map(Path::to_path_buf)
        .ok_or_else(|| EnsureError::Invalid("reposDir starts with ~ and there is no home".into()))
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = crate::git_command::git(dir, args)?
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git could not be started: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Whether `path` is the top level of a git clone whose `origin` is `owner/repo` on GitHub; the
/// error says what the path is instead. Only reads.
fn check_clone(path: &Path, owner: &str, repo: &str) -> Result<(), String> {
    check_clone_with(path, &format!("{owner}/{repo}"), |url| {
        parse_remote(url).is_some_and(|r| {
            r.owner.eq_ignore_ascii_case(owner) && r.name.eq_ignore_ascii_case(repo)
        })
    })
}

/// Whether `path` is the top level of a git clone whose configured `origin` URL `is_origin`
/// accepts; `what` names the repository in the error. Only reads.
pub(crate) fn check_clone_with(
    path: &Path,
    what: &str,
    is_origin: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let shown = path.display();
    if !path.is_dir() {
        return Err(format!("{shown} exists and is not a directory"));
    }
    let top = git(path, &["rev-parse", "--show-toplevel"])
        .map_err(|_| format!("{shown} exists and is not a git clone"))?;
    let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same(Path::new(&top), path) {
        return Err(format!(
            "{shown} exists and is inside the git clone {top}, not a clone of its own"
        ));
    }
    // The configured URL, not `remote get-url` (which applies `insteadOf` rewrites).
    let url = origin_url(path)
        .map_err(|_| format!("{shown} exists and is a git clone without an origin"))?;
    if is_origin(&url) {
        Ok(())
    } else {
        Err(format!(
            "{shown} exists and is a clone of {url}, not of {what}"
        ))
    }
}

/// The configured `remote.origin.url` of the clone at `path`.
pub(crate) fn origin_url(path: &Path) -> Result<String, String> {
    git(path, &["config", "--get", "remote.origin.url"])
}

/// The clone of `owner/repo` at its path (below its source root, else under `template`), without
/// cloning or fetching: `None` when nothing is at any path, `Occupied` when something else is.
/// Only reads.
pub fn locate(
    home: Option<&Path>,
    template: &str,
    roots: &[SourceRoot],
    owner: &str,
    repo: &str,
) -> Result<Option<PathBuf>, EnsureError> {
    for path in candidates(home, template, roots, owner, repo)? {
        if std::fs::symlink_metadata(&path).is_err() {
            continue;
        }
        check_clone(&path, owner, repo).map_err(EnsureError::Occupied)?;
        return Ok(Some(path));
    }
    Ok(None)
}

/// Fetches `origin` in the clone of `owner/repo` when there is one (below its source root, else
/// under `template`), clones it into the first path otherwise (`gh repo clone`), and refuses
/// anything else at a path.
pub fn ensure(
    gh: &dyn Gh,
    home: Option<&Path>,
    template: &str,
    roots: &[SourceRoot],
    owner: &str,
    repo: &str,
) -> Result<Ensured, EnsureError> {
    if let Some(path) = locate(home, template, roots, owner, repo)? {
        crate::remote_git::git(&path, &["fetch", "origin"]).map_err(EnsureError::Failed)?;
        return Ok(Ensured {
            path: path.to_string_lossy().into_owned(),
            cloned: false,
        });
    }
    let path = expected(home, template, roots, owner, repo)?;
    let path_str = path.to_string_lossy().into_owned();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            EnsureError::Failed(format!("{} could not be created: {e}", parent.display()))
        })?;
    }
    let args = [
        "repo".to_owned(),
        "clone".to_owned(),
        format!("{owner}/{repo}"),
        path_str.clone(),
    ];
    match gh.run(&args) {
        Ok(out) if out.code == Some(0) => Ok(Ensured {
            path: path_str,
            cloned: true,
        }),
        Ok(out) => Err(EnsureError::Failed(format!(
            "gh repo clone {owner}/{repo} failed: {}",
            out.stderr.trim()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            Err(EnsureError::Failed("gh is not installed".into()))
        }
        Err(e) => Err(EnsureError::Failed(format!("gh could not be started: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn repos_dir_defaults_and_reads_the_user_value() {
        assert_eq!(repos_dir(&Value::Null), DEFAULT_REPOS_DIR);
        assert_eq!(repos_dir(&json!({"reposDir": "  "})), DEFAULT_REPOS_DIR);
        assert_eq!(repos_dir(&json!({"reposDir": 3})), DEFAULT_REPOS_DIR);
        assert_eq!(
            repos_dir(&json!({"reposDir": "/srv/{owner}-{repo}"})),
            "/srv/{owner}-{repo}"
        );
    }

    #[test]
    fn target_expands_home_owner_and_repo() {
        // An absolute path on every OS.
        let home = std::env::temp_dir();
        assert_eq!(
            target(DEFAULT_REPOS_DIR, Some(&home), "GravionLabs", "poimen").unwrap(),
            home.join("Source/GravionLabs/poimen")
        );
    }

    #[test]
    fn target_refuses_bad_names_relative_paths_and_a_missing_home() {
        for (owner, repo) in [("..", "x"), ("o", ""), ("o/x", "r"), ("o", "r r")] {
            assert!(
                matches!(
                    target(DEFAULT_REPOS_DIR, Some(Path::new("/h")), owner, repo),
                    Err(EnsureError::Invalid(_))
                ),
                "{owner}/{repo}"
            );
        }
        assert!(matches!(
            target("src/{repo}", Some(Path::new("/h")), "o", "r"),
            Err(EnsureError::Invalid(_))
        ));
        assert!(matches!(
            target(DEFAULT_REPOS_DIR, None, "o", "r"),
            Err(EnsureError::Invalid(_))
        ));
    }

    fn root(path: &str, owner: &str) -> SourceRoot {
        SourceRoot {
            path: path.into(),
            provider: "github".into(),
            url: format!("https://github.com/{owner}"),
        }
    }

    /// `gh repo clone` that only creates the directory, and records the target.
    struct MakeDir(std::sync::Mutex<Vec<String>>);

    impl Gh for MakeDir {
        fn run(&self, args: &[String]) -> io::Result<Output> {
            std::fs::create_dir_all(&args[3]).unwrap();
            self.0.lock().unwrap().push(args[3].clone());
            Ok(Output {
                code: Some(0),
                stdout: String::new(),
                stderr: String::new(),
            })
        }
    }

    #[test]
    fn root_target_uses_the_root_of_the_owner_only() {
        let home = std::env::temp_dir();
        let roots = [
            root("~/src/acme", "Acme"),
            SourceRoot {
                path: "~/az".into(),
                provider: "azure-devops".into(),
                url: "https://dev.azure.com/acme/P".into(),
            },
        ];
        assert_eq!(
            root_target(&roots, Some(&home), "acme", "app"),
            Some(home.join("src/acme/app"))
        );
        assert_eq!(root_target(&roots, Some(&home), "other", "app"), None);
        assert_eq!(root_target(&roots, Some(&home), "acme", ".."), None);
        assert_eq!(root_target(&roots, None, "acme", "app"), None);
        assert_eq!(root_target(&[], Some(&home), "acme", "app"), None);
    }

    #[test]
    fn ensure_clones_below_the_root_and_keeps_repos_dir_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let template = home.join("{owner}-{repo}").to_string_lossy().into_owned();
        let roots = [root(&home.join("src").to_string_lossy(), "acme")];
        let gh = MakeDir(Default::default());

        // Without a root the target is under `reposDir`.
        let _ = ensure(&gh, Some(&home), &template, &[], "acme", "app");
        // With a root of the owner it is below the root; another owner keeps `reposDir`.
        let _ = ensure(&gh, Some(&home), &template, &roots, "acme", "web");
        let _ = ensure(&gh, Some(&home), &template, &roots, "other", "web");
        let made = gh.0.lock().unwrap().clone();
        assert_eq!(
            made,
            [
                home.join("acme-app"),
                home.join("src").join("web"),
                home.join("other-web")
            ]
            .map(|p| p.to_string_lossy().into_owned())
        );
    }

    #[cfg(unix)]
    #[test]
    fn ensure_gives_up_on_a_fetch_that_hangs() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let clone = home.join("acme-app");
        std::fs::create_dir(&clone).unwrap();
        git(&clone, &["init", "-q"]).unwrap();
        let url = "https://github.com/acme/app.git";
        git(&clone, &["remote", "add", "origin", url]).unwrap();
        // The URL is rewritten to a local repository whose server never answers.
        let key = format!("url.{}.insteadOf", clone.display());
        git(&clone, &["config", &key, url]).unwrap();
        crate::remote_git::tests::hang_origin(&clone);
        let template = home.join("{owner}-{repo}").to_string_lossy().into_owned();
        let gh = MakeDir(Default::default());
        let err = crate::remote_git::with_limit(std::time::Duration::from_secs(1), || {
            ensure(&gh, Some(&home), &template, &[], "acme", "app")
        });
        assert!(
            matches!(&err, Err(EnsureError::Failed(e)) if e == "git fetch origin did not answer within 1 s"),
            "{err:?}"
        );
    }

    #[test]
    fn locate_refuses_a_foreign_directory_at_the_root_target() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let template = home.join("{owner}-{repo}").to_string_lossy().into_owned();
        let roots = [root(&home.join("src").to_string_lossy(), "acme")];
        assert_eq!(
            locate(Some(&home), &template, &roots, "acme", "app").unwrap(),
            None
        );
        // Something that is no clone at the root's path stops, as under `reposDir`.
        std::fs::create_dir_all(home.join("src").join("app")).unwrap();
        assert!(matches!(
            locate(Some(&home), &template, &roots, "acme", "app"),
            Err(EnsureError::Occupied(_))
        ));
    }
}
