use super::*;
use poimen_core::github::Output;
use std::io;
use std::sync::Mutex;
use std::time::Duration;

const TEAM: &str = r#"{"name":"Web","defaultTeam":{"id":"t1","name":"Bob's Team"}}"#;
const ITERATION: &str = r#"[{"id":"i1","name":"Sprint 1"}]"#;
const TYPES: &str = r#"{"count":2,"value":[
  {"name":"Bug","states":[{"name":"New","category":"Proposed"},
    {"name":"Resolved","category":"Completed"},{"name":"Removed","category":"Removed"}]},
  {"name":"Task","states":[{"name":"Resolved","category":"Resolved"},
    {"name":"Done","category":"Completed"}]}]}"#;
const ITEMS: &str = r#"[
  {"id":1,"fields":{"System.Id":1,"System.WorkItemType":"Bug","System.Title":"Broken",
    "System.State":"New","System.AssignedTo":{"displayName":"Ada","uniqueName":"ada@x.com"}}},
  {"id":2,"fields":{"System.WorkItemType":"Task","System.Title":"Fix it",
    "System.State":"Resolved","System.Parent":1}},
  {"id":3,"fields":{"System.WorkItemType":"Bug","System.Title":"Old","System.State":"Resolved"}}
]"#;

type Answer = Box<dyn Fn(&[String]) -> io::Result<Output> + Send + Sync>;

/// A fake `az` that answers by argv, since the projects are read in parallel.
struct Az {
    answer: Answer,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Runner for &Az {
    fn az(&self, args: &[String]) -> io::Result<Output> {
        self.calls.lock().unwrap().push(args.to_vec());
        (self.answer)(args)
    }
    fn now(&self) -> Duration {
        Duration::from_secs(1_000_000)
    }
}

fn az(answer: impl Fn(&[String]) -> io::Result<Output> + Send + Sync + 'static) -> Az {
    Az {
        answer: Box::new(answer),
        calls: Mutex::new(vec![]),
    }
}

fn output(code: i32, stdout: &str, stderr: &str) -> io::Result<Output> {
    Ok(Output {
        code: Some(code),
        stdout: stdout.into(),
        stderr: stderr.into(),
    })
}

fn answers(
    iteration: &'static str,
    items: String,
) -> impl Fn(&[String]) -> io::Result<Output> + Send + Sync {
    move |args| match (args[0].as_str(), args[1].as_str()) {
        ("devops", "project") => output(0, TEAM, ""),
        ("devops", "invoke") => output(0, TYPES, ""),
        ("boards", "iteration") => output(0, iteration, ""),
        ("boards", "query") if args[3].contains("@Me") => output(0, r#"[{"id":2}]"#, ""),
        ("boards", "query") => output(0, &items, ""),
        other => panic!("unexpected az call {other:?}"),
    }
}

/// A known repository with its root, `/src/<name>`.
fn repo(project: &str, name: &str) -> (String, AzureRepo) {
    let repo = AzureRepo {
        organization: "acme".into(),
        project: project.into(),
        name: name.into(),
    };
    (format!("/src/{name}"), repo)
}

fn one() -> Vec<Project> {
    projects(vec![repo("O'Brien Web", "site")])
}

fn items_of(result: &WorkItems) -> (&[WorkItem], bool) {
    match &result.projects[0].outcome {
        Outcome::Ok { items, truncated } => (items, *truncated),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_project_counts_once_with_all_its_repositories() {
    let found = projects(vec![
        repo("Web", "site"),
        repo("web", "api"),
        repo("WEB", "SITE"),
        repo("Ops", "infra"),
    ]);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].repos, ["acme/Web/site", "acme/Web/api"]);
    assert_eq!(found[1].name, "Ops");
    // Parallel to `repos`; a second clone of a repository adds nothing.
    assert_eq!(found[0].roots, ["/src/site", "/src/api"]);
    assert_eq!(found[1].roots, ["/src/infra"]);
}

#[test]
fn names_with_spaces_and_quotes_are_argv_and_escaped_in_wiql() {
    let fake = az(answers(ITERATION, ITEMS.into()));
    load_projects(&Client::new(&fake), one());
    let calls = fake.calls.lock().unwrap();
    assert_eq!(
        calls[0],
        [
            "devops",
            "project",
            "show",
            "--organization",
            "https://dev.azure.com/acme",
            "--project",
            "O'Brien Web",
            "--output",
            "json",
            "--only-show-errors"
        ]
    );
    assert_eq!(calls[1][4..6], ["--team", "Bob's Team"]);
    assert_eq!(calls[1][6..8], ["--timeframe", "current"]);
    let query = &calls[3];
    assert_eq!(query[..3], ["boards", "query", "--wiql"]);
    assert!(query[3].contains("[System.TeamProject] = 'O''Brien Web'"));
    assert!(query[3].contains(r"@CurrentIteration('[O''Brien Web]\Bob''s Team')"));
    // "Resolved" is open for a task, so only the states closed in every type are in the query.
    assert!(query[3].contains("[System.State] NOT IN ('Done', 'Removed')"));
}

#[test]
fn open_items_with_parent_assignee_mine_and_url() {
    let fake = az(answers(ITERATION, ITEMS.into()));
    let result = load_projects(&Client::new(&fake), one());
    let (items, truncated) = items_of(&result);
    assert!(!truncated);
    // The resolved bug is completed; the resolved task is not.
    assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(items[0].assignee.as_deref(), Some("Ada"));
    assert_eq!((items[0].parent, items[0].mine), (None, false));
    assert_eq!((items[1].parent, items[1].mine), (Some(1), true));
    assert_eq!(items[1].kind, "Task");
    assert_eq!(
        items[0].url,
        "https://dev.azure.com/acme/O%27Brien%20Web/_workitems/edit/1"
    );
    assert_eq!(result.projects[0].project, "acme/O'Brien Web");
}

#[test]
fn a_long_list_is_cut_and_says_so() {
    let many: Vec<String> = (1..=ITEM_LIMIT + 1)
        .map(|id| format!(r#"{{"id":{id},"fields":{{"System.State":"New"}}}}"#))
        .collect();
    let fake = az(answers(ITERATION, format!("[{}]", many.join(","))));
    let result = load_projects(&Client::new(&fake), one());
    let (items, truncated) = items_of(&result);
    assert_eq!(items.len(), ITEM_LIMIT);
    assert!(truncated);
}

#[test]
fn an_empty_iteration_and_a_team_without_one_differ() {
    let fake = az(answers(ITERATION, String::new()));
    let result = load_projects(&Client::new(&fake), one());
    assert_eq!(items_of(&result), (&[][..], false));
    // No "@Me" query for nothing.
    assert_eq!(fake.calls.lock().unwrap().len(), 4);

    let fake = az(answers("[]", ITEMS.into()));
    let result = load_projects(&Client::new(&fake), one());
    assert_eq!(
        result.projects[0].outcome,
        Outcome::NoIteration {
            team: "Bob's Team".into()
        }
    );
}

#[test]
fn errors_name_the_fix_and_no_project_starts_no_az() {
    let fake = az(|_| output(1, "", "Please run 'az login' to setup account."));
    let result = load_projects(&Client::new(&fake), one());
    let Outcome::Error { error, message } = &result.projects[0].outcome else {
        panic!("{result:?}");
    };
    assert_eq!(*error, AzError::NotLoggedIn);
    assert!(message.ends_with("Run: az login"));

    let fake = az(|args| panic!("unexpected az call {args:?}"));
    assert!(
        load_projects(&Client::new(&fake), Vec::new())
            .projects
            .is_empty()
    );
}

#[test]
fn every_project_names_the_address_of_its_items_whatever_its_status() {
    let url = "https://dev.azure.com/acme/O%27Brien%20Web/_workitems/edit/";
    for fake in [
        az(answers(ITERATION, ITEMS.into())),
        az(answers("[]", ITEMS.into())),
        az(|_| output(1, "", "Please run 'az login' to setup account.")),
    ] {
        let result = load_projects(&Client::new(&fake), one());
        assert_eq!(result.projects[0].item_url, url);
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(wire["projects"][0]["itemUrl"], url);
        assert_eq!(
            wire["projects"][0]["roots"],
            serde_json::json!(["/src/site"])
        );
    }
}
