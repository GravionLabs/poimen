//! What "Copy remote URL" of a line needs (#1325): the GitHub repository, the pushed upstream
//! commit, the path of the file in that commit and its text there. Read-only git, no fetch.

use serde::Serialize;

use crate::git::run_bytes;

/// Above this a file of the upstream commit is not sent (the same cap as the diff).
const MAX_TEXT: usize = 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RemoteSource {
    /// `https://github.com/<owner>/<repo>` of the upstream's remote; `None` for another forge.
    pub base: Option<String>,
    /// The commit the upstream branch points to; `None` without an upstream.
    pub sha: Option<String>,
    /// The path of the file in that commit (follows a rename); `None` without an upstream.
    pub path: Option<String>,
    /// The text of the file in that commit; `None` when it is not there or not text.
    pub text: Option<String>,
}

/// `https://github.com/o/r` of a GitHub remote URL (https, scp-like ssh or `ssh://`).
pub fn github_base(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = ["https://", "http://", "ssh://", "git://"]
        .iter()
        .find_map(|p| url.strip_prefix(p))
        .map(|r| r.split_once('@').map_or(r, |(_, host)| host))
        .and_then(|r| r.strip_prefix("github.com/"))
        .or_else(|| url.strip_prefix("git@github.com:"))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, repo) = rest.split_once('/')?;
    if owner.is_empty() || repo.is_empty() || repo.contains('/') {
        return None;
    }
    Some(format!("https://github.com/{owner}/{repo}"))
}

/// The old path of `path` in `git diff --name-status -M` output (`R087\told\tnew`).
pub fn renamed_from(output: &str, path: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let mut parts = line.split('\t');
        let status = parts.next()?;
        let (old, new) = (parts.next()?, parts.next()?);
        (status.starts_with('R') && new == path).then(|| old.to_owned())
    })
}

fn git_text(dir: &str, args: &[&str]) -> Option<String> {
    let out = run_bytes(dir, args).ok()?;
    let text = String::from_utf8(out).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The remote source of `path` (relative to `dir`) at the upstream commit of the checked out branch.
pub fn read(dir: &str, path: &str) -> RemoteSource {
    let Some(sha) = git_text(
        dir,
        &["rev-parse", "--verify", "--quiet", "@{upstream}^{commit}"],
    ) else {
        return RemoteSource::default();
    };
    let remote = git_text(dir, &["rev-parse", "--abbrev-ref", "@{upstream}"])
        .and_then(|name| name.split_once('/').map(|(r, _)| r.to_owned()))
        .unwrap_or_else(|| "origin".into());
    let base = git_text(dir, &["config", "--get", &format!("remote.{remote}.url")])
        .and_then(|url| github_base(&url));
    let diff = git_text(dir, &["diff", "--name-status", "-M", &sha, "--"]).unwrap_or_default();
    let upstream_path = renamed_from(&diff, path).unwrap_or_else(|| path.to_owned());
    let text = run_bytes(dir, &["show", &format!("{sha}:{upstream_path}")])
        .ok()
        .filter(|b| b.len() <= MAX_TEXT)
        .and_then(|b| String::from_utf8(b).ok());
    RemoteSource {
        base,
        sha: Some(sha),
        path: Some(upstream_path),
        text,
    }
}

/// The remote source of one file for "Copy remote URL" (read-only git).
#[tauri::command]
pub async fn remote_source(dir: String, path: String) -> Result<RemoteSource, String> {
    tauri::async_runtime::spawn_blocking(move || read(&dir, &path))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_remotes_of_every_form() {
        let want = Some("https://github.com/o/r".to_owned());
        for url in [
            "https://github.com/o/r.git",
            "https://github.com/o/r",
            "https://user@github.com/o/r.git",
            "git@github.com:o/r.git",
            "ssh://git@github.com/o/r.git",
            "https://github.com/o/r/",
        ] {
            assert_eq!(github_base(url), want, "{url}");
        }
    }

    #[test]
    fn other_forges_have_no_base() {
        for url in [
            "https://dev.azure.com/o/p/_git/r",
            "git@gitlab.com:o/r.git",
            "https://github.com/o",
            "https://github.com/o/r/extra",
            "/local/path",
        ] {
            assert_eq!(github_base(url), None, "{url}");
        }
    }

    #[test]
    fn a_rename_gives_the_old_path() {
        let out = "M\ta.ts\nR087\told/b.ts\tnew/b.ts\nA\tc.ts";
        assert_eq!(renamed_from(out, "new/b.ts").as_deref(), Some("old/b.ts"));
        assert_eq!(renamed_from(out, "a.ts"), None);
    }
}
