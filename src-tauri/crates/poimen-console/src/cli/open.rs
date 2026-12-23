//! `poimen open <owner/name>#<n> [--pr <n>] | <link>`.

use poimen_core::item_link;

use super::Command;

/// Both forms end in the same link, written again from what the app's parser read: only that
/// reaches the opener of the system.
pub(super) fn parse(args: &[String]) -> Result<Command, String> {
    let (mut item, mut pr) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--pr" if pr.is_some() => return Err("--pr is given twice".into()),
            "--pr" => pr = Some(it.next().ok_or("--pr needs a number")?.as_str()),
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            word if item.is_none() => item = Some(word),
            word => return Err(format!("unexpected argument `{word}`")),
        }
    }
    let item = item.ok_or("missing <owner/name>#<n> or a poimen:// link")?;
    let target = if item.contains("://") {
        if pr.is_some() {
            return Err("--pr goes with <owner/name>#<n>; a link names its own".into());
        }
        item_link::parse(item)?
    } else {
        let (repo, issue) = item
            .split_once('#')
            .ok_or_else(|| format!("`{item}` is not <owner/name>#<n> or a poimen:// link"))?;
        // A `&` would add parameters to the link the words are written into.
        if [repo, issue, pr.unwrap_or_default()]
            .iter()
            .any(|word| word.contains('&'))
        {
            return Err("`&` is not part of a repository or a number".into());
        }
        item_link::parse(&link(repo, issue, pr))?
    };
    Ok(Command::Open {
        link: link(
            target.repo(),
            &target.issue().to_string(),
            target.pr().map(|n| n.to_string()).as_deref(),
        ),
    })
}

fn link(repo: &str, issue: &str, pr: Option<&str>) -> String {
    let pr = pr.map(|n| format!("&pr={n}")).unwrap_or_default();
    format!("poimen://task?repo={repo}&issue={issue}{pr}")
}
