//! The issue or pull request of a local gh-aw run (ADR 0038, "`${{ github.* }}` expressions"): read
//! with `gh` when the run starts, so the agent gets the item as GitHub has it, and the check which
//! kind of item the expressions of a workflow need.

use agent_scripts::expand::{self, EVENT_EXPRESSIONS, Event, EventKind, Values};
use poimen_core::github::Runner;
use poimen_protocol::{ScriptEvent, ScriptEventKind};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The item a run is asked for, as the GitHub view names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Item {
    pub kind: ItemKind,
    /// `owner/name`.
    pub repo: String,
    pub number: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Issue,
    Pr,
}

/// Whether `prompt` reads `${{ github.* }}`.
pub fn needed(prompt: &str) -> bool {
    expand::placeholders(prompt)
        .iter()
        .any(|p| EVENT_EXPRESSIONS.contains(p))
}

/// Why `prompt` does not run for an item of `kind`: the library's reason for its first expression
/// that has no value there. `None` when all of them have one.
pub fn refusal(prompt: &str, kind: ScriptEventKind) -> Option<String> {
    let values = Values {
        event: Some(Event {
            kind: match kind {
                ScriptEventKind::Issue => EventKind::Issue,
                ScriptEventKind::PullRequest => EventKind::PullRequest,
            },
            number: 0,
            title: String::new(),
            body: String::new(),
            url: String::new(),
            repository: String::new(),
            actor: String::new(),
        }),
        ..Values::default()
    };
    // One expression at a time: inputs and the size of the prompt are not what is asked here.
    expand::placeholders(prompt)
        .into_iter()
        .filter(|p| EVENT_EXPRESSIONS.contains(p))
        .find_map(|p| expand::expand(&format!("{{{p}}}"), &BTreeMap::new(), &values).err())
        .map(|e| e.to_string())
}

/// `poimen-server` of this build, whose `script-run` takes the event: beside the app, else on the
/// login-shell `PATH`.
pub fn server() -> Result<PathBuf, String> {
    use crate::poimen_server::{Runner as _, SystemRunner};
    SystemRunner::new()
        .resolve()
        .ok_or_else(|| "poimen-server not found next to poimen or on PATH".to_owned())
}

#[derive(Deserialize)]
struct View {
    number: u64,
    title: String,
    #[serde(default)]
    body: Option<String>,
    url: String,
}

fn gh(runner: &impl Runner, args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let out = runner.gh(&args).map_err(|e| format!("gh: {e}"))?;
    if out.code != Some(0) {
        let reason = out.stderr.trim();
        return Err(if reason.is_empty() {
            "gh failed".to_owned()
        } else {
            format!("gh: {reason}")
        });
    }
    Ok(out.stdout)
}

fn is_repo(repo: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && !p.starts_with('-')
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    repo.split_once('/')
        .is_some_and(|(owner, name)| part(owner) && part(name))
}

/// The event context of `item`: its title, body and URL from GitHub, the actor from the `gh` login.
pub fn fetch(runner: &impl Runner, item: &Item) -> Result<ScriptEvent, String> {
    if !is_repo(&item.repo) {
        return Err(format!("{}: not a repository name", item.repo));
    }
    let (command, kind) = match item.kind {
        ItemKind::Issue => ("issue", ScriptEventKind::Issue),
        ItemKind::Pr => ("pr", ScriptEventKind::PullRequest),
    };
    let number = item.number.to_string();
    let json = gh(
        runner,
        &[
            command,
            "view",
            &number,
            "--repo",
            &item.repo,
            "--json",
            "number,title,body,url",
        ],
    )?;
    let view: View = serde_json::from_str(&json).map_err(|e| format!("gh: {e}"))?;
    if view.number != item.number {
        return Err(format!("gh answered #{} for #{number}", view.number));
    }
    let actor = gh(runner, &["api", "user", "--jq", ".login"])?;
    Ok(ScriptEvent {
        kind,
        number: view.number,
        title: view.title,
        body: view.body.unwrap_or_default(),
        url: view.url,
        repository: item.repo.clone(),
        actor: actor.trim().to_owned(),
    })
}
