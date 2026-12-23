//! The link that names an item of a repository:
//! `poimen://task?repo=<owner/name>&issue=<n>&pr=<n>` (`pr` is optional). It comes from outside, so
//! everything the format does not name is refused, and a [`Target`] only exists checked.

use serde::{Deserialize, Serialize};

/// The longest link that is read, in characters.
const LINK_MAX: usize = 300;
/// The longest account and repository name of GitHub.
const OWNER_MAX: usize = 39;
const NAME_MAX: usize = 100;

/// An issue of a repository on github.com, and the pull request that belongs to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawTarget")]
pub struct Target {
    /// `owner/name`.
    repo: String,
    issue: u32,
    pr: Option<u32>,
}

/// A target as the webview sends it back, not checked yet.
#[derive(Deserialize)]
struct RawTarget {
    repo: String,
    issue: u32,
    pr: Option<u32>,
}

impl TryFrom<RawTarget> for Target {
    type Error = String;

    fn try_from(raw: RawTarget) -> Result<Self, String> {
        if raw.issue == 0 || raw.pr == Some(0) {
            return Err("the numbers of an item start at 1".into());
        }
        check_repo(&raw.repo)?;
        Ok(Self {
            repo: raw.repo,
            issue: raw.issue,
            pr: raw.pr,
        })
    }
}

impl Target {
    pub fn repo(&self) -> &str {
        &self.repo
    }

    pub fn owner(&self) -> &str {
        self.repo.split_once('/').map_or("", |(owner, _)| owner)
    }

    pub fn name(&self) -> &str {
        self.repo.split_once('/').map_or("", |(_, name)| name)
    }

    pub fn issue(&self) -> u32 {
        self.issue
    }

    pub fn pr(&self) -> Option<u32> {
        self.pr
    }
}

/// Reads `text` as a link to an item; the error is the reason for the user.
pub fn parse(text: &str) -> Result<Target, String> {
    if text.chars().count() > LINK_MAX {
        return Err(format!("the link is longer than {LINK_MAX} characters"));
    }
    let (scheme, rest) = text
        .trim()
        .split_once("://")
        .ok_or("this is not a link that starts with poimen://")?;
    if !scheme.eq_ignore_ascii_case("poimen") {
        return Err("the link does not start with poimen://".into());
    }
    let (kind, query) = rest.split_once('?').unwrap_or((rest, ""));
    if kind != "task" {
        return Err("the link does not name a task (poimen://task?…)".into());
    }
    let (mut repo, mut issue, mut pr) = (None, None, None);
    for pair in query.split('&').filter(|_| !query.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let slot = match key {
            "repo" => &mut repo,
            "issue" => &mut issue,
            "pr" => &mut pr,
            _ => return Err(format!("the link has an unknown parameter {key:?}")),
        };
        if slot.replace(value).is_some() {
            return Err(format!("the link has the parameter {key} twice"));
        }
    }
    // URL encoders write the slash of `owner/name` as `%2F`; nothing else of a name is encoded.
    let repo = repo
        .ok_or("the link has no repo")?
        .replacen("%2F", "/", 1)
        .replacen("%2f", "/", 1);
    check_repo(&repo)?;
    Ok(Target {
        repo,
        issue: number("issue", issue.ok_or("the link has no issue")?)?,
        pr: pr.map(|value| number("pr", value)).transpose()?,
    })
}

/// A positive number that GitHub's API takes (a signed 32-bit integer).
fn number(key: &str, value: &str) -> Result<u32, String> {
    let digits = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
    value
        .parse()
        .ok()
        .filter(|n| digits && (1..=i32::MAX as u32).contains(n))
        .ok_or_else(|| format!("{key} is not a positive number"))
}

/// Whether `repo` is `owner/name` as GitHub allows the two names.
fn check_repo(repo: &str) -> Result<(), String> {
    let valid = |s: &str, max: usize, extra: &str| {
        (1..=max).contains(&s.len())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    let ok = repo.split_once('/').is_some_and(|(owner, name)| {
        valid(owner, OWNER_MAX, "-_")
            && !owner.starts_with('-')
            && valid(name, NAME_MAX, "-_.")
            && name != "."
            && name != ".."
            && !name.to_ascii_lowercase().ends_with(".git")
    });
    if ok {
        Ok(())
    } else {
        Err("repo is not a GitHub repository (owner/name)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_valid_link_gives_the_repository_and_the_numbers() {
        for (link, repo, issue, pr) in [
            (
                "poimen://task?repo=acme/web.app&issue=12&pr=34",
                "acme/web.app",
                12,
                Some(34),
            ),
            ("poimen://task?issue=7&repo=a-b_c/d", "a-b_c/d", 7, None),
            ("POIMEN://task?repo=acme%2Fapp&issue=1", "acme/app", 1, None),
            (" poimen://task?repo=o/r&issue=5\n", "o/r", 5, None),
        ] {
            let target = parse(link).unwrap();
            assert_eq!(
                (target.repo(), target.issue(), target.pr()),
                (repo, issue, pr),
                "{link}"
            );
        }
    }

    #[test]
    fn anything_else_is_refused_with_the_reason() {
        const REPO: &str = "repo is not a GitHub repository (owner/name)";
        const ISSUE: &str = "issue is not a positive number";
        for (link, reason) in [
            ("", "this is not a link that starts with poimen://"),
            (
                "poimen:task",
                "this is not a link that starts with poimen://",
            ),
            (
                "https://task?repo=o/r&issue=1",
                "the link does not start with poimen://",
            ),
            (
                "poimen://run?repo=o/r&issue=1",
                "the link does not name a task (poimen://task?…)",
            ),
            (
                "poimen://task/x?repo=o/r&issue=1",
                "the link does not name a task (poimen://task?…)",
            ),
            ("poimen://task", "the link has no repo"),
            ("poimen://task?issue=1", "the link has no repo"),
            ("poimen://task?repo=o/r", "the link has no issue"),
            (
                "poimen://task?repo=o/r&issue=1&prompt=x",
                "the link has an unknown parameter \"prompt\"",
            ),
            (
                "poimen://task?repo=o/r&issue=1&",
                "the link has an unknown parameter \"\"",
            ),
            (
                "poimen://task?repo=o/r&issue=1&issue=2",
                "the link has the parameter issue twice",
            ),
            (
                "poimen://task?repo=o/r&repo=o/r&issue=1",
                "the link has the parameter repo twice",
            ),
            (
                "poimen://task?repo=o/r&issue=1&pr=2&pr=",
                "the link has the parameter pr twice",
            ),
            ("poimen://task?repo=o&issue=1", REPO),
            ("poimen://task?repo=/r&issue=1", REPO),
            ("poimen://task?repo=o/&issue=1", REPO),
            ("poimen://task?repo=o/r/x&issue=1", REPO),
            ("poimen://task?repo=o/..&issue=1", REPO),
            ("poimen://task?repo=-o/r&issue=1", REPO),
            ("poimen://task?repo=o/r.git&issue=1", REPO),
            ("poimen://task?repo=o/r r&issue=1", REPO),
            ("poimen://task?repo=o/r%20x&issue=1", REPO),
            ("poimen://task?repo=ö/r&issue=1", REPO),
            ("poimen://task?repo=o/r&issue=0", ISSUE),
            ("poimen://task?repo=o/r&issue=-1", ISSUE),
            ("poimen://task?repo=o/r&issue=+1", ISSUE),
            ("poimen://task?repo=o/r&issue=", ISSUE),
            ("poimen://task?repo=o/r&issue=1#x", ISSUE),
            ("poimen://task?repo=o/r&issue=2147483648", ISSUE),
            (
                "poimen://task?repo=o/r&issue=1&pr=0",
                "pr is not a positive number",
            ),
            (
                "poimen://task?repo=o/r&issue=1&pr",
                "pr is not a positive number",
            ),
        ] {
            assert_eq!(parse(link), Err(reason.to_owned()), "{link}");
        }
    }

    #[test]
    fn a_link_may_have_300_characters_and_no_more() {
        // Leading zeros fill the number up.
        let link = |len: usize| {
            let head = "poimen://task?repo=o/r&issue=";
            format!("{head}{:0>1$}", 7, len - head.len())
        };
        assert_eq!(parse(&link(300)).unwrap().issue(), 7);
        assert_eq!(
            parse(&link(301)),
            Err("the link is longer than 300 characters".into())
        );
    }

    #[test]
    fn a_target_from_the_webview_is_checked_again() {
        let read = |v| serde_json::from_value::<Target>(v).ok();
        assert!(read(json!({"repo": "o/r", "issue": 1, "pr": null})).is_some());
        assert_eq!(
            read(json!({"repo": "o/../x", "issue": 1, "pr": null})),
            None
        );
        assert_eq!(read(json!({"repo": "o/r", "issue": 0, "pr": null})), None);
        assert_eq!(read(json!({"repo": "o/r", "issue": 1, "pr": 0})), None);
    }
}
