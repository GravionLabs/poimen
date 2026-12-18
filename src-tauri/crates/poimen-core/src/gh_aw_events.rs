//! The event triggers of a gh-aw workflow (`slash_command`, `label_command`, `issues`,
//! `pull_request`) as the triggers of an agent script (#2193): which events of GitHub start a local
//! run, who may start one, and the event context a run gets. `poimen-server` polls the events.
//! What polling cannot see (`edited`, `synchronize`, filters such as `branches`) does not start a
//! run; a filter poimen does not apply switches its trigger off instead of widening it.

use std::path::Path;

use poimen_protocol::{ScriptEvent, ScriptEventKind};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::github_triggers::LIST_PREFIX;

/// The activity types of `issues` that polling can see.
const ISSUE_TYPES: [&str; 7] = [
    "opened",
    "closed",
    "reopened",
    "labeled",
    "unlabeled",
    "assigned",
    "unassigned",
];
/// The activity types of `pull_request` that polling can see.
const PULL_TYPES: [&str; 8] = [
    "opened",
    "closed",
    "reopened",
    "labeled",
    "unlabeled",
    "assigned",
    "unassigned",
    "ready_for_review",
];
/// GitHub's default types of `pull_request` that polling can see.
const PULL_DEFAULT: [&str; 2] = ["opened", "reopened"];
/// The roles of gh-aw's `on.roles` that can start a local run: write access or more.
const WRITERS: [&str; 3] = ["admin", "maintain", "write"];
/// Keys of `on` that hold back a run of GitHub and that a local run does not apply.
const GATES: [&str; 7] = [
    "manual-approval",
    "skip-author-associations",
    "skip-if-check-failing",
    "skip-if-match",
    "skip-if-no-match",
    "skip-roles",
    "stop-after",
];

/// Where a slash command or a label command is listened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// The body of a new issue.
    Issues,
    /// A comment on an issue.
    IssueComment,
    /// The body of a new pull request, and for a label command the pull request.
    PullRequest,
    /// A comment on a pull request.
    PullRequestComment,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum Kind {
    /// `/name` as the first word of a body or a comment.
    SlashCommand {
        names: Vec<String>,
        places: Vec<Place>,
    },
    /// The label `name` is added.
    LabelCommand {
        names: Vec<String>,
        places: Vec<Place>,
    },
    /// `names`: the labels `labeled` and `unlabeled` are limited to; empty for any.
    Issues {
        types: Vec<String>,
        names: Vec<String>,
    },
    PullRequest {
        types: Vec<String>,
        names: Vec<String>,
    },
}

/// One event trigger of a workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventTrigger {
    #[serde(flatten)]
    pub kind: Kind,
    /// The repository roles that may start a run, of [`WRITERS`].
    pub roles: Vec<String>,
}

/// What of GitHub a trigger needs to be asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sources {
    /// New issues and pull requests.
    pub opened: bool,
    /// New comments.
    pub comments: bool,
    /// The events of issues and pull requests (labels, closing, …).
    pub actions: bool,
}

impl Sources {
    pub fn or(self, other: Self) -> Self {
        Self {
            opened: self.opened || other.opened,
            comments: self.comments || other.comments,
            actions: self.actions || other.actions,
        }
    }
}

/// What happened on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A new issue or pull request.
    Opened,
    /// A new comment with this body.
    Comment(String),
    /// Another activity type; `label` of `labeled` and `unlabeled`.
    Did {
        action: String,
        label: Option<String>,
    },
}

/// One event of an issue or a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Happened {
    pub id: u64,
    pub at_ms: u64,
    pub action: Action,
    pub number: u64,
    pub pull: bool,
    pub title: String,
    pub body: String,
    pub url: String,
    /// Who did it.
    pub actor: String,
    pub bot: bool,
}

/// `name` or `[name, …]`; control characters could hide what the consent names.
fn names(value: &Value) -> Result<Vec<String>, String> {
    let list = match value {
        Value::Array(items) => items.iter().map(Value::as_str).collect(),
        other => vec![other.as_str()],
    };
    list.into_iter()
        .map(|n| {
            n.map(str::trim)
                .filter(|n| !n.is_empty() && !n.contains(char::is_control))
                .map(str::to_owned)
        })
        .collect::<Option<Vec<_>>>()
        .filter(|l| !l.is_empty())
        .ok_or_else(|| "a name must be a non-empty string".to_owned())
}

/// The keys of `map` must be of `known`: an unknown filter would be ignored and widen the trigger.
fn only(map: &serde_json::Map<String, Value>, known: &[&str]) -> Result<(), String> {
    match map.keys().find(|k| !known.contains(&k.as_str())) {
        Some(key) => Err(format!("the filter {key} is not applied by a local run")),
        None => Ok(()),
    }
}

fn places(value: Option<&Value>, all: &[(&str, &[Place])]) -> Result<Vec<Place>, String> {
    let listed = match value {
        None | Some(Value::Null) => vec!["*".to_owned()],
        Some(v) => names(v)?,
    };
    let mut out = Vec::new();
    for (name, places) in all {
        if listed.iter().any(|l| l == name || l == "*") {
            for place in *places {
                if !out.contains(place) {
                    out.push(*place);
                }
            }
        }
    }
    if out.is_empty() {
        return Err("none of its events can be detected by polling".into());
    }
    Ok(out)
}

fn slash_command(value: &Value, stem: &str) -> Result<Kind, String> {
    let (name, events) = match value {
        Value::Object(map) => {
            only(map, &["name", "events"])?;
            (map.get("name"), map.get("events"))
        }
        other => (Some(other), None),
    };
    let names = match name {
        None | Some(Value::Null) => vec![stem.to_owned()],
        Some(v) => names(v)?,
    };
    let places = places(
        events,
        &[
            ("issues", &[Place::Issues]),
            ("issue_comment", &[Place::IssueComment]),
            ("pull_request", &[Place::PullRequest]),
            ("pull_request_comment", &[Place::PullRequestComment]),
        ],
    )?;
    Ok(Kind::SlashCommand {
        names: names
            .iter()
            .map(|n| n.trim_start_matches('/').to_owned())
            .collect(),
        places,
    })
}

fn label_command(value: &Value, stem: &str) -> Result<Kind, String> {
    let (name, events) = match value {
        Value::Object(map) => {
            only(map, &["name", "names", "events"])?;
            (
                map.get("name").or_else(|| map.get("names")),
                map.get("events"),
            )
        }
        other => (Some(other), None),
    };
    let names = match name {
        None | Some(Value::Null) => vec![stem.to_owned()],
        Some(v) => names(v)?,
    };
    let places = places(
        events,
        &[
            ("issues", &[Place::Issues]),
            ("pull_request", &[Place::PullRequest]),
        ],
    )?;
    Ok(Kind::LabelCommand { names, places })
}

/// The types and label names of `issues` or `pull_request`.
fn activity(
    value: &Value,
    known: &[&str],
    default: &[&str],
) -> Result<(Vec<String>, Vec<String>), String> {
    let empty = serde_json::Map::new();
    let map = match value {
        Value::Null => &empty,
        Value::Object(map) => map,
        _ => return Err("it must be a mapping".into()),
    };
    // `forks` only widens what GitHub runs; `lock-for-agent` changes nothing about the trigger.
    only(map, &["types", "names", "forks", "lock-for-agent"])?;
    let labels = match map.get("names") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => names(v)?,
    };
    let types = match map.get("types") {
        None | Some(Value::Null) => default.iter().map(|t| (*t).to_owned()).collect(),
        Some(v) => {
            let listed = names(v)?;
            let kept: Vec<String> = (listed.iter())
                .filter(|t| known.contains(&t.as_str()))
                .cloned()
                .collect();
            if kept.is_empty() {
                return Err(format!(
                    "none of the types {} can be detected by polling",
                    listed.join(", ")
                ));
            }
            kept
        }
    };
    Ok((types, labels))
}

/// `on.roles` narrowed to the roles with write access.
fn roles(value: Option<&Value>) -> Vec<String> {
    let all = || WRITERS.iter().map(|r| (*r).to_owned()).collect();
    match value.map(names) {
        None => all(),
        Some(Ok(listed)) if listed.iter().any(|r| r == "all") => all(),
        Some(Ok(listed)) => WRITERS
            .iter()
            .filter(|w| {
                listed
                    .iter()
                    .any(|l| l == *w || (**w == "maintain" && l == "maintainer"))
            })
            .map(|r| (*r).to_owned())
            .collect(),
        Some(Err(_)) => Vec::new(),
    }
}

/// The entries `{gh_aw: …}` of the event triggers of `on`, the frontmatter value of the workflow
/// file `file`; one that cannot be used is `{gh_aw_error: "on.<key>: …"}`.
fn entries(on: &Value, file: &Path) -> Vec<Value> {
    let stem = file
        .file_stem()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let map = match on {
        // The shorthand `on: /name`.
        Value::String(s) if s.trim().starts_with('/') => {
            let mut map = serde_json::Map::new();
            map.insert("slash_command".into(), json!(s.trim()));
            map
        }
        Value::Object(map) => map.clone(),
        _ => return Vec::new(),
    };
    let roles = roles(map.get("roles"));
    let gate = GATES.iter().find(|g| map.contains_key(**g));
    let mut out = Vec::new();
    for (key, value) in &map {
        let kind = match key.as_str() {
            "slash_command" => slash_command(value, &stem),
            "label_command" => label_command(value, &stem),
            "issues" => activity(value, &ISSUE_TYPES, &ISSUE_TYPES)
                .map(|(types, names)| Kind::Issues { types, names }),
            "pull_request" => activity(value, &PULL_TYPES, &PULL_DEFAULT)
                .map(|(types, names)| Kind::PullRequest { types, names }),
            _ => continue,
        };
        let kind = kind.and_then(|kind| {
            if let Some(gate) = gate {
                Err(format!("on.{gate} is not applied by a local run"))
            } else if roles.is_empty() {
                Err("on.roles names no role with write access".into())
            } else {
                Ok(kind)
            }
        });
        out.push(match kind {
            Ok(kind) => json!({ "gh_aw": EventTrigger { kind, roles: roles.clone() } }),
            Err(e) => json!({ "gh_aw_error": format!("on.{key}: {e}") }),
        });
    }
    out
}

/// The event triggers of `on` as entries of an agent script; see [`parse`].
pub fn of<V: Serialize, T: DeserializeOwned>(on: Option<&V>, file: &Path) -> Vec<T> {
    let Some(on) = on.and_then(|v| serde_json::to_value(v).ok()) else {
        return Vec::new();
    };
    entries(&on, file)
        .into_iter()
        .filter_map(|t| serde_json::from_value(t).ok())
        .collect()
}

/// The event trigger `value`, item `i` of `triggers`; `None` for one that is none. Only the
/// triggers of a gh-aw workflow are read this way.
pub fn parse(i: usize, value: &Value) -> Option<Result<EventTrigger, String>> {
    if let Some(error) = value.get("gh_aw_error") {
        let error = error.as_str().unwrap_or_default();
        return Some(Err(format!("triggers[{i}]: {error}")));
    }
    let trigger = value.get("gh_aw")?;
    Some(serde_json::from_value(trigger.clone()).map_err(|e| format!("triggers[{i}]: {e}")))
}

/// The text of an event trigger in a list of scripts; `None` for one that is none.
pub fn list_text(value: &Value) -> Option<String> {
    parse(0, value).map(|t| match t {
        Ok(t) => format!("{LIST_PREFIX}{}", t.text()),
        Err(_) => "unknown trigger".to_owned(),
    })
}

impl EventTrigger {
    /// The trigger in words, as the trust dialog and the lists show it.
    pub fn text(&self) -> String {
        let of = |names: &[String]| {
            if names.is_empty() {
                String::new()
            } else {
                format!(" (label {})", names.join(", "))
            }
        };
        let targets = |places: &[Place]| {
            let issue = places
                .iter()
                .any(|p| matches!(p, Place::Issues | Place::IssueComment));
            let pull = places
                .iter()
                .any(|p| matches!(p, Place::PullRequest | Place::PullRequestComment));
            match (issue, pull) {
                (true, false) => "an issue",
                (false, true) => "a pull request",
                _ => "an issue or pull request",
            }
        };
        match &self.kind {
            Kind::SlashCommand { names, places } => format!(
                "when /{} is written on {}",
                names.join(", /"),
                targets(places)
            ),
            Kind::LabelCommand { names, places } => format!(
                "when a label {} is added to {}",
                names.join(", "),
                targets(places)
            ),
            Kind::Issues { types, names } => {
                format!("when an issue is {}{}", types.join(", "), of(names))
            }
            Kind::PullRequest { types, names } => {
                format!("when a pull request is {}{}", types.join(", "), of(names))
            }
        }
    }

    pub fn sources(&self) -> Sources {
        match &self.kind {
            Kind::SlashCommand { places, .. } => Sources {
                opened: places
                    .iter()
                    .any(|p| matches!(p, Place::Issues | Place::PullRequest)),
                comments: places
                    .iter()
                    .any(|p| matches!(p, Place::IssueComment | Place::PullRequestComment)),
                actions: false,
            },
            Kind::LabelCommand { .. } => Sources {
                actions: true,
                ..Sources::default()
            },
            Kind::Issues { types, .. } | Kind::PullRequest { types, .. } => Sources {
                opened: types.iter().any(|t| t == "opened"),
                comments: false,
                actions: types.iter().any(|t| t != "opened"),
            },
        }
    }

    /// What `event` is for this trigger, in words; `None` when the trigger does not fire on it.
    pub fn matches(&self, event: &Happened) -> Option<String> {
        let item = if event.pull { "pull request" } else { "issue" };
        let (number, actor) = (event.number, &event.actor);
        // GitHub labels do not differ by case alone.
        let has = |names: &[String], label: &str| {
            names
                .iter()
                .any(|n| n.to_lowercase() == label.to_lowercase())
        };
        let done = |types: &[String], names: &[String]| {
            let (action, label) = match &event.action {
                Action::Opened => ("opened", None),
                Action::Did { action, label } => (action.as_str(), label.as_deref()),
                Action::Comment(_) => return None,
            };
            let labeled = matches!(action, "labeled" | "unlabeled");
            let listed = !labeled || names.is_empty() || label.is_some_and(|l| has(names, l));
            (types.iter().any(|t| t == action) && listed)
                .then(|| format!("{item} #{number} {action} by {actor}"))
        };
        match &self.kind {
            Kind::SlashCommand { names, places } => {
                let (text, place) = match (&event.action, event.pull) {
                    (Action::Opened, false) => (&event.body, Place::Issues),
                    (Action::Opened, true) => (&event.body, Place::PullRequest),
                    (Action::Comment(text), false) => (text, Place::IssueComment),
                    (Action::Comment(text), true) => (text, Place::PullRequestComment),
                    (Action::Did { .. }, _) => return None,
                };
                let first = text.split_whitespace().next()?.strip_prefix('/')?;
                let name = names.iter().find(|n| *n == first)?;
                places
                    .contains(&place)
                    .then(|| format!("/{name} on {item} #{number} by {actor}"))
            }
            Kind::LabelCommand { names, places } => {
                let Action::Did { action, label } = &event.action else {
                    return None;
                };
                let label = label.as_deref().filter(|l| has(names, l))?;
                let place = if event.pull {
                    Place::PullRequest
                } else {
                    Place::Issues
                };
                (action == "labeled" && places.contains(&place))
                    .then(|| format!("label {label} on {item} #{number} by {actor}"))
            }
            Kind::Issues { types, names } => done(types, names).filter(|_| !event.pull),
            Kind::PullRequest { types, names } => done(types, names).filter(|_| event.pull),
        }
    }

    /// Whether a user with the role `role_name` and the permission `permission` of the repository
    /// (as GitHub's permission endpoint answers) may start a run.
    pub fn allows(&self, role_name: &str, permission: &str) -> bool {
        // A custom role has its own name; `permission` says what it grants.
        let role = if ["admin", "maintain", "write", "triage", "read", "none"].contains(&role_name)
        {
            role_name
        } else {
            permission
        };
        self.roles.iter().any(|r| r == role)
    }
}

/// Why `prompt` does not run for the item of `event`: it reads fields of the other kind.
pub fn refusal(prompt: &str, pull: bool) -> Option<&'static str> {
    let (other, reason) = if pull {
        (
            "{github.event.issue.",
            "it reads issue fields, and this is a pull request",
        )
    } else {
        (
            "{github.event.pull_request.",
            "it reads pull request fields, and this is an issue",
        )
    };
    prompt.contains(other).then_some(reason)
}

/// The event context of a run of `repository` started by `event`, for a workflow with `prompt` (as
/// the library reads it). gh-aw's sanitized text of a comment is the comment itself; the library
/// computes it from title and body, so for a prompt that reads neither of them a comment is given
/// as the body.
pub fn context(event: &Happened, repository: &str, prompt: &str) -> ScriptEvent {
    let reads_item = [".title}", ".body}"].iter().any(|end| prompt.contains(end));
    let (title, body) = match &event.action {
        Action::Comment(comment) if !reads_item => (String::new(), comment.clone()),
        _ => (event.title.clone(), event.body.clone()),
    };
    ScriptEvent {
        kind: if event.pull {
            ScriptEventKind::PullRequest
        } else {
            ScriptEventKind::Issue
        },
        number: event.number,
        title,
        body,
        url: event.url.clone(),
        repository: repository.to_owned(),
        actor: event.actor.clone(),
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// The time of a timestamp of GitHub.
pub fn at_ms(value: &Value) -> Option<u64> {
    let at: jiff::Timestamp = value.as_str()?.parse().ok()?;
    u64::try_from(at.as_millisecond()).ok()
}

/// The login and whether it is a bot.
fn user(value: &Value) -> Option<(String, bool)> {
    let login = value["login"].as_str()?.to_owned();
    let bot = value["type"] == "Bot" || login.ends_with("[bot]");
    Some((login, bot))
}

/// `id`, `at`, `action` and `user` with the fields of the issue or pull request `issue`.
fn happened(id: u64, at: &Value, action: Action, by: &Value, issue: &Value) -> Option<Happened> {
    let (actor, bot) = user(by)?;
    Some(Happened {
        id,
        at_ms: at_ms(at)?,
        action,
        number: issue["number"].as_u64()?,
        pull: issue.get("pull_request").is_some_and(|p| !p.is_null()),
        title: text(&issue["title"]),
        body: text(&issue["body"]),
        url: text(&issue["html_url"]),
        actor,
        bot,
    })
}

/// An entry of `repos/{repo}/issues`: the issue or pull request was opened. Its id is its number.
pub fn opened(item: &Value) -> Option<Happened> {
    let number = item["number"].as_u64()?;
    happened(
        number,
        &item["created_at"],
        Action::Opened,
        &item["user"],
        item,
    )
}

/// An entry of `repos/{repo}/issues/comments` on the issue or pull request `issue`.
pub fn commented(comment: &Value, issue: &Value) -> Option<Happened> {
    happened(
        comment["id"].as_u64()?,
        &comment["created_at"],
        Action::Comment(text(&comment["body"])),
        &comment["user"],
        issue,
    )
}

/// An entry of `repos/{repo}/issues/events`. Of `assigned` and `unassigned` GitHub's `actor` is the
/// assignee: who did it is `assigner`, and an entry without one is nobody's.
pub fn acted(event: &Value) -> Option<Happened> {
    let name = event["event"].as_str()?;
    let by = match name {
        "assigned" | "unassigned" => &event["assigner"],
        _ => &event["actor"],
    };
    let action = Action::Did {
        action: name.to_owned(),
        label: event["label"]["name"].as_str().map(str::to_owned),
    };
    happened(
        event["id"].as_u64()?,
        &event["created_at"],
        action,
        by,
        &event["issue"],
    )
}

#[cfg(test)]
#[path = "gh_aw_events_tests.rs"]
mod tests;
