//! Parsing of the GitHub remote of a repository: `github.com` or a configured `github.hosts` entry.

use crate::github::Repo;
use crate::github_hosts;

/// `owner/name` and host of a GitHub remote URL (`github.com` or a configured
/// `github.hosts` entry); `None` for any other host.
pub fn parse_remote(url: &str) -> Option<Repo> {
    parse_remote_with(url, &github_hosts::configured())
}

/// Like [`parse_remote`], with the configured `hosts` given.
pub fn parse_remote_with(url: &str, hosts: &[String]) -> Option<Repo> {
    let url = url.trim();
    let (authority, path) = if let Some((_, after)) = url.split_once("://") {
        after.split_once('/')?
    } else {
        // scp-like `user@host:owner/name`: the colon comes before any slash
        let (authority, path) = url.split_once(':')?;
        if authority.contains('/') {
            return None;
        }
        (authority, path)
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split_once(':').map_or(host, |(h, _)| h);
    if !github_hosts::is_github(host, hosts) {
        return None;
    }
    let host = if host.eq_ignore_ascii_case("ssh.github.com") {
        github_hosts::GITHUB_COM.to_owned()
    } else {
        host.to_ascii_lowercase()
    };
    let rest = path.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (valid(owner) && valid(name)).then(|| Repo {
        host,
        owner: owner.to_owned(),
        name: name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(o: &str, n: &str) -> Option<Repo> {
        Some(Repo {
            host: "github.com".into(),
            owner: o.into(),
            name: n.into(),
        })
    }

    #[test]
    fn github_com_remotes_carry_the_host_github_com() {
        for url in [
            "https://github.com/o/r.git",
            "git@github.com:o/r.git",
            "ssh://git@github.com:22/o/r",
            "git@ssh.github.com:o/r.git",
            "https://GitHub.com/o/r",
        ] {
            assert_eq!(parse_remote_with(url, &[]), repo("o", "r"), "{url}");
        }
    }

    #[test]
    fn remotes_of_a_configured_host_carry_that_host() {
        let hosts = vec!["ghe.example.com".to_owned()];
        let ghes = |o: &str, n: &str| {
            Some(Repo {
                host: "ghe.example.com".into(),
                owner: o.into(),
                name: n.into(),
            })
        };
        for url in [
            "https://ghe.example.com/acme/tool.git",
            "https://tok@GHE.example.com/acme/tool/",
            "git@ghe.example.com:acme/tool.git",
            "ssh://git@ghe.example.com/acme/tool.git",
            "ssh://git@ghe.example.com:2222/acme/tool",
        ] {
            assert_eq!(
                parse_remote_with(url, &hosts),
                ghes("acme", "tool"),
                "{url}"
            );
            assert_eq!(parse_remote_with(url, &[]), None, "{url}");
        }
    }

    #[test]
    fn an_unconfigured_host_is_not_a_github_remote() {
        let hosts = vec!["ghe.example.com".to_owned()];
        assert_eq!(
            parse_remote_with("git@other.example.com:o/r.git", &hosts),
            None
        );
        assert_eq!(
            parse_remote_with("https://ghe.example.com.evil.io/o/r", &hosts),
            None
        );
        assert_eq!(parse_remote_with("https://ghe.example.com/o", &hosts), None);
    }
}
