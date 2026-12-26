//! The unresolved review threads of a pull request, for the Changes tab (#2572). Read-only: one
//! GraphQL query through the `gh` client. The text of a thread is another person's and is handed on
//! as it is; its `path` is only shown, never used to read a file.

use std::path::Path;

use poimen_core::headless::cut;
use serde::Serialize;
use serde_json::{Value, json};

use crate::changes::{same_commit, validate};
use crate::git::run_bytes;
use crate::github::{Client, GhError, Repo, Runner, repo_of};

/// Longest comment body handed to the frontend.
const BODY_LIMIT: usize = 8 * 1024;
const CUT_MARK: &str = "\n[... cut ...]";

const QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { repository(owner: $owner, name: $name) { pullRequest(number: $number) { number state headRefOid isCrossRepository reviewThreads(first: 100) { pageInfo { hasNextPage } nodes { id isResolved isOutdated path line startLine originalLine originalStartLine diffSide startDiffSide anchor: comments(first: 1) { nodes { diffHunk } } comments(first: 30) { nodes { author { login } body createdAt url isMinimized } } } } } } }";

/// The answer of `changes_review_threads`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ThreadsResult {
    /// No threads to show: no GitHub repository, a closed pull request or one from a fork.
    None,
    #[serde(rename_all = "camelCase")]
    Ok {
        number: u64,
        /// The head commit of the pull request on GitHub; the lines of the threads are its lines.
        pr_head: String,
        /// The local `HEAD`; empty when it cannot be read.
        head: String,
        /// `head` is not the commit `pr_head`.
        stale: bool,
        /// GitHub has more threads than the ones read.
        more: bool,
        threads: Vec<ReviewThread>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewThread {
    pub id: String,
    pub path: String,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub original_line: Option<u32>,
    pub side: Side,
    pub outdated: bool,
    /// The code the thread was written on; empty when GitHub names none.
    pub quote: String,
    pub comments: Vec<ThreadComment>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadComment {
    /// `None` for a deleted account.
    pub author: Option<String>,
    pub body: String,
    pub created_at: String,
    pub url: String,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn line(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}

/// A repository-relative path that is safe to show as one.
fn shown_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with(['/', '\\'])
        && !Path::new(path).is_absolute()
        && path.as_bytes().get(1) != Some(&b':')
        && !path.split(['/', '\\']).any(|part| part == "..")
        && !path.chars().any(char::is_control)
}

fn body_of(body: &str) -> String {
    if body.len() <= BODY_LIMIT {
        body.to_owned()
    } else {
        format!("{}{CUT_MARK}", cut(body, BODY_LIMIT))
    }
}

/// The last `lines` lines of `side` in the diff hunk of a thread's first comment. The hunk belongs
/// to the commit the comment was written on and ends at the commented line.
fn quote_of(hunk: &str, side: Side, lines: u32) -> String {
    let marker = match side {
        Side::Left => '-',
        Side::Right => '+',
    };
    let of_side: Vec<&str> = hunk
        .lines()
        .skip_while(|l| !l.starts_with("@@"))
        .skip(1)
        .filter_map(|l| l.strip_prefix([marker, ' ']))
        .collect();
    let first = of_side.len().saturating_sub(lines as usize);
    of_side[first..].join("\n")
}

/// `quote_of` for one thread of the answer, with the number of lines counted in the original commit.
fn quote_of_thread(node: &Value, side: Side) -> String {
    let Some(end) = line(&node["originalLine"]) else {
        return String::new();
    };
    let lines = match line(&node["originalStartLine"]) {
        Some(start) if node["startDiffSide"] == node["diffSide"] => end.saturating_sub(start) + 1,
        _ => 1,
    };
    let hunk = node["anchor"]["nodes"][0]["diffHunk"].as_str();
    hunk.map_or_else(String::new, |hunk| quote_of(hunk, side, lines))
}

fn comment_of(node: &Value) -> Option<ThreadComment> {
    if node["isMinimized"].as_bool() == Some(true) {
        return None;
    }
    Some(ThreadComment {
        author: node["author"]["login"].as_str().map(str::to_owned),
        body: body_of(node["body"].as_str()?),
        created_at: text(&node["createdAt"]),
        url: text(&node["url"]),
    })
}

fn thread_of(node: &Value) -> Option<ReviewThread> {
    if node["isResolved"].as_bool() == Some(true) {
        return None;
    }
    let path = node["path"].as_str().filter(|p| shown_path(p))?;
    let comments: Vec<ThreadComment> = node["comments"]["nodes"]
        .as_array()?
        .iter()
        .filter_map(comment_of)
        .collect();
    if comments.is_empty() {
        return None;
    }
    let side = if node["diffSide"] == "LEFT" {
        Side::Left
    } else {
        Side::Right
    };
    Some(ReviewThread {
        id: node["id"].as_str()?.to_owned(),
        path: path.to_owned(),
        line: line(&node["line"]),
        start_line: line(&node["startLine"]),
        original_line: line(&node["originalLine"]),
        side,
        outdated: node["isOutdated"].as_bool() == Some(true),
        quote: quote_of_thread(node, side),
        comments,
    })
}

/// The threads of one answer of `QUERY`, with no local `HEAD` yet, so stale.
pub fn parse(answer: &Value) -> Result<ThreadsResult, GhError> {
    let node = &answer["data"]["repository"]["pullRequest"];
    let Some(number) = node["number"].as_u64() else {
        let message = answer["errors"][0]["message"]
            .as_str()
            .unwrap_or("unexpected GitHub answer");
        return Err(GhError::Other {
            message: message.to_owned(),
        });
    };
    // A missing `isCrossRepository` counts as a fork.
    if node["state"] != "OPEN" || node["isCrossRepository"].as_bool() != Some(false) {
        return Ok(ThreadsResult::None);
    }
    let page = &node["reviewThreads"];
    Ok(ThreadsResult::Ok {
        number,
        pr_head: text(&node["headRefOid"]),
        head: String::new(),
        stale: true,
        more: page["pageInfo"]["hasNextPage"].as_bool() == Some(true),
        threads: page["nodes"]
            .as_array()
            .map(|nodes| nodes.iter().filter_map(thread_of).collect())
            .unwrap_or_default(),
    })
}

/// Reads the threads with one call on the host of `repo`, cached by the client.
pub fn threads_of<R: Runner>(
    client: &Client<R>,
    repo: &Repo,
    number: u64,
) -> Result<ThreadsResult, GhError> {
    let vars = json!({ "owner": repo.owner, "name": repo.name, "number": number });
    parse(&client.graphql(&repo.host, QUERY, &vars)?)
}

/// The threads of pull request `number` of the repository of `dir`.
pub fn load<R: Runner>(
    client: &Client<R>,
    dir: &str,
    number: u64,
    home: Option<&Path>,
) -> Result<ThreadsResult, GhError> {
    let top = validate(dir, home).map_err(|message| GhError::Other { message })?;
    let Some(repo) = repo_of(Path::new(&top)) else {
        return Ok(ThreadsResult::None);
    };
    let mut result = threads_of(client, &repo, number)?;
    if let ThreadsResult::Ok {
        pr_head,
        head,
        stale,
        ..
    } = &mut result
    {
        *head = run_bytes(&top, &["rev-parse", "HEAD"])
            .map(|b| String::from_utf8_lossy(&b).trim().to_owned())
            .unwrap_or_default();
        *stale = !same_commit(pr_head, head);
    }
    Ok(result)
}

/// The unresolved review threads of pull request `number` of the repository of `dir`.
#[tauri::command]
pub async fn changes_review_threads(
    client: tauri::State<'_, crate::GithubClient>,
    dir: String,
    number: u64,
) -> Result<ThreadsResult, GhError> {
    let client = client.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        load(&client, &dir, number, crate::home_dir().as_deref())
    })
    .await
    .map_err(|e| GhError::Other {
        message: e.to_string(),
    })?
}

#[cfg(test)]
#[path = "review_threads_tests.rs"]
mod tests;
