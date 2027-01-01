//! The release notes of poimen's own releases on GitHub, read only when the user opens them
//! (`core/release-notes.ts`). The repository is fixed here.

use poimen_core::release_download::{BoundedCurl, Fetch};
use serde::{Deserialize, Serialize};

/// The 30 most recent releases; the dialog links the page with all of them.
const URL: &str = "https://api.github.com/repos/GravionLabs/poimen/releases?per_page=30";

/// 30 releases are about 1.7 MB.
const CURL: BoundedCurl = BoundedCurl {
    max_seconds: 20,
    max_bytes: 8 * 1024 * 1024,
};

/// The notes of one release (`HxReleaseNote` of Helix).
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct ReleaseNote {
    version: String,
    notes: String,
}

/// What is read of one release of the GitHub API.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
}

/// The published releases newer than `since`, or the recent ones without it, newest first.
#[tauri::command]
pub(crate) async fn release_notes(since: Option<String>) -> Result<Vec<ReleaseNote>, String> {
    tauri::async_runtime::spawn_blocking(move || read(&CURL, since.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

fn read(fetch: &dyn Fetch, since: Option<&str>) -> Result<Vec<ReleaseNote>, String> {
    select(&fetch.get(URL)?, since)
}

/// Chooses, orders and cuts the releases of the answer text.
fn select(answer: &[u8], since: Option<&str>) -> Result<Vec<ReleaseNote>, String> {
    let releases: Vec<Release> = serde_json::from_slice(answer)
        .map_err(|e| format!("the list of releases cannot be read: {e}"))?;
    // A pre-release comes before its version: `1.2.0` is newer than `1.2.0-rc.1`.
    let since = since.and_then(|s| {
        let (core, pre) = match s.split_once('-') {
            Some((core, _)) => (core, true),
            None => (s, false),
        };
        Some((version(core)?, !pre))
    });
    let mut chosen: Vec<_> = releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| Some((version(&r.tag_name)?, r.body.unwrap_or_default())))
        .filter(|(v, _)| since.is_none_or(|seen| (*v, true) > seen))
        .collect();
    chosen.sort_by_key(|(v, _)| std::cmp::Reverse(*v));
    Ok(chosen
        .into_iter()
        .map(|((major, minor, patch), body)| {
            let version = format!("{major}.{minor}.{patch}");
            let notes = cut_header(&body, &version).to_owned();
            ReleaseNote { version, notes }
        })
        .collect())
}

/// `[v]X.Y.Z` as numbers; anything else is no version.
fn version(tag: &str) -> Option<(u64, u64, u64)> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut next = || {
        let part = parts.next()?;
        part.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        part.parse::<u64>().ok()
    };
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

/// `body` after the changelog heading `## [version]`, or all of it without that heading.
fn cut_header<'a>(body: &'a str, version: &str) -> &'a str {
    let heading = format!("## [{version}]");
    let mut end = 0;
    for line in body.split_inclusive('\n') {
        end += line.len();
        if line.starts_with(&heading) {
            return body[end..].trim();
        }
    }
    body.trim()
}

#[cfg(test)]
mod tests;
