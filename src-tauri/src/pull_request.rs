//! Creating a pull request for the branch of a space from the Changes view (#996): the state that
//! decides whether to offer it, a draft of title and body from the commits and the diff through a
//! headless call of an agent harness (shared with the commit message, `commit_message`), and
//! `gh pr create` with the body on stdin. Nothing is forced; the branch is never pushed here.
//! The provider comes from `origin` (`Remote`, #1001): GitHub through `gh`, Azure DevOps through
//! `az repos pr` (`azure_pulls.rs`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use poimen_core::harness::{self, Harness};
use serde::Serialize;
use serde_json::Value;

use crate::azure_pulls::{self, AzureRepo};
use crate::changes::validate;
use crate::commit_message::{DIFF_LIMIT, TIMEOUT, clean, run, shorten, tracked};
use crate::git::{base_ref, run_bytes};
use crate::github::{Client, GhError, Repo, Runner, repo_of};
use crate::pull_stack::{StackBase, heads_argv, parse_heads, stack_base_of};
use poimen_core::azure_devops::{Client as AzClient, Runner as AzRunner};

/// Bytes of the commit list given to the harness.
const LOG_LIMIT: usize = 8_000;

/// An open pull request of the branch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OpenPull {
    pub number: u64,
    pub url: String,
    /// The branch the pull request targets (`baseRefName`); unknown for Azure DevOps.
    pub base: Option<String>,
}

/// Where the pull request of a repository lives, by its `origin`.
#[derive(Debug, Clone, PartialEq)]
pub enum Provider {
    GitHub,
    AzureDevOps(AzureRepo),
}

impl Provider {
    /// An Azure DevOps `origin` is Azure DevOps; anything else is GitHub as before.
    pub fn of(top: &str) -> Self {
        azure_pulls::repo_of(Path::new(top)).map_or(Provider::GitHub, Provider::AzureDevOps)
    }

    fn name(&self) -> &'static str {
        match self {
            Provider::GitHub => "github",
            Provider::AzureDevOps(_) => "azure-devops",
        }
    }
}

/// What the Changes view needs to offer "Create pull request...".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PullState {
    /// `github` or `azure-devops`: the dialog hides what the provider does not have.
    pub provider: &'static str,
    /// The checked out branch; `None` on a detached HEAD.
    pub branch: Option<String>,
    /// The base branch by the rule of `git::base_ref`, without the `origin/` prefix.
    pub base: Option<String>,
    /// `origin/<branch>` exists.
    pub pushed: bool,
    /// An open pull request has this branch as head.
    pub existing: Option<OpenPull>,
    /// Head branches of the open pull requests other than this branch's own ("Stack on #N"); GitHub
    /// only, empty when the lookup fails.
    pub stack_bases: Vec<StackBase>,
    /// The base of the open pull request of this branch when it is the head of another open pull
    /// request, so this branch is stacked on it; the Changes diff compares against it.
    pub stack_base: Option<String>,
    /// Azure DevOps only: the lookup failed (no `az`, no extension, not logged in); the text names
    /// the fix. The dialog shows it; `existing` is then unknown.
    pub error: Option<String>,
}

/// A drafted title and body.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Draft {
    pub title: String,
    pub body: String,
}

/// A created pull request.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Created {
    pub number: u64,
    pub url: String,
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

fn branch_of(top: &str) -> Option<String> {
    let name = text(run_bytes(top, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()?);
    (!name.is_empty() && name != "HEAD").then_some(name)
}

fn base_name(top: &str) -> Option<String> {
    base_ref(top).map(|r| r.strip_prefix("origin/").unwrap_or(&r).to_owned())
}

/// `gh pr list` argv for the open pull requests with head `branch`.
fn list_argv(repo: &Repo, branch: &str) -> Vec<String> {
    [
        "pr",
        "list",
        "--head",
        branch,
        "--state",
        "open",
        "--json",
        "number,url,baseRefName",
        "--limit",
        "1",
        "-R",
        &format!("{}/{}", repo.owner, repo.name),
    ]
    .map(String::from)
    .to_vec()
}

fn parse_open(body: &str) -> Result<Option<OpenPull>, GhError> {
    let v: Value = serde_json::from_str(body).map_err(|e| GhError::Other {
        message: format!("unexpected GitHub answer: {e}"),
    })?;
    Ok(v.as_array().and_then(|a| a.first()).and_then(|p| {
        Some(OpenPull {
            number: p.get("number")?.as_u64()?,
            url: p.get("url")?.as_str()?.to_owned(),
            base: p
                .get("baseRefName")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }))
}

/// The pull request state of the branch of `dir`. The open-pull-request lookup goes straight to
/// GitHub and is skipped (None) for a detached HEAD or an unpushed branch.
pub fn state<R: Runner, A: AzRunner>(
    client: &Client<R>,
    az: &AzClient<A>,
    dir: &str,
    home: Option<&Path>,
) -> Result<PullState, String> {
    let top = validate(dir, home)?;
    let provider = Provider::of(&top);
    let branch = branch_of(&top);
    let base = base_name(&top);
    let pushed = branch.as_deref().is_some_and(|b| {
        run_bytes(
            &top,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/remotes/origin/{b}"),
            ],
        )
        .is_ok()
    });
    let mut existing = None;
    let mut error = None;
    let mut stack_bases = Vec::new();
    if let (true, Some(b)) = (pushed, branch.as_deref()) {
        match &provider {
            Provider::GitHub => {
                let repo =
                    repo_of(Path::new(&top)).ok_or("This repository has no GitHub remote")?;
                let out = client
                    .read_fresh(&repo.host, &list_argv(&repo, b))
                    .map_err(|e| format!("{e:?}"))?;
                existing = parse_open(&out).map_err(|e| format!("{e:?}"))?;
                // A failed lookup only leaves the picker without suggestions.
                if let Ok(heads) = client.read_fresh(&repo.host, &heads_argv(&repo)) {
                    stack_bases = parse_heads(&heads, b);
                }
            }
            Provider::AzureDevOps(repo) => match azure_pulls::open_pull(az, repo, b) {
                Ok(open) => {
                    existing = open.map(|(number, url)| OpenPull {
                        number,
                        url,
                        base: None,
                    });
                }
                Err(e) => error = Some(azure_pulls::error_text(&e)),
            },
        }
    }
    let stack_base = stack_base_of(existing.as_ref(), &stack_bases);
    Ok(PullState {
        provider: provider.name(),
        branch,
        base,
        pushed,
        existing,
        stack_bases,
        stack_base,
        error,
    })
}

/// A branch name usable as a ref argument: not empty, no leading `-`, no whitespace or `..`.
pub(crate) fn valid_ref(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.contains("..")
        && !name.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn prompt(branch: &str, base: &str, log: &str, diff: &str) -> String {
    format!(
        "Write the title and the description of a GitHub pull request for the branch `{branch}` \
         into `{base}`.\nRules: the first line is the title, a Conventional Commit style \
         `type(scope): summary` in the imperative, at most 72 characters; then a blank line and \
         the description in Markdown: what changed and why, short. Reply with the text only: no \
         code fence around it, no explanation.\n\nCommits:\n{log}\n\nDiff:\n{diff}"
    )
}

/// Splits a reply into title (first non-blank line, without a leading `#` or backticks) and body.
pub(crate) fn split_draft(reply: &str) -> Option<Draft> {
    let reply = clean(reply);
    let (first, rest) = reply.split_once('\n').unwrap_or((&reply, ""));
    let title = first
        .trim()
        .trim_start_matches('#')
        .trim()
        .trim_matches('`')
        .trim();
    (!title.is_empty()).then(|| Draft {
        title: title.to_owned(),
        body: rest.trim().to_owned(),
    })
}

fn draft_in(
    dir: &str,
    harness: &Harness,
    base: &str,
    flag: &AtomicBool,
    home: Option<&Path>,
) -> Result<Draft, String> {
    let top = validate(dir, home)?;
    if !valid_ref(base) {
        return Err(format!("{base:?} is not a valid base branch"));
    }
    let base_ref = format!("origin/{base}");
    if run_bytes(&top, &["rev-parse", "--verify", "--quiet", &base_ref]).is_err() {
        return Err(format!("{base_ref} does not exist; fetch first"));
    }
    let branch = branch_of(&top).ok_or("HEAD is detached")?;
    let range = format!("{base_ref}..HEAD");
    let log = text(run_bytes(
        &top,
        &["log", "--no-color", "--format=%h %s%n%b", &range],
    )?);
    let diff = run_bytes(
        &top,
        &[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            &format!("{base_ref}...HEAD"),
        ],
    )?;
    if log.is_empty() && diff.is_empty() {
        return Err(format!("The branch has no commits beyond {base_ref}"));
    }
    let diff = String::from_utf8_lossy(&diff);
    let log = crate::commit_message::cut(&log, LOG_LIMIT);
    let message = prompt(&branch, base, log, &shorten(&diff, DIFF_LIMIT));
    let argv = harness::build_print_argv(harness, &message)
        .ok_or_else(|| format!("{} has no printArgs", harness.id))?;
    if flag.load(Ordering::SeqCst) {
        return Err("Cancelled".into());
    }
    let reply = run(&argv, &top, flag, TIMEOUT)?;
    split_draft(&reply).ok_or_else(|| format!("{} returned no title", harness.id))
}

/// `gh pr create` argv; the body comes on stdin (`--body-file -`), argv only, never a shell.
pub fn create_argv(
    repo: &Repo,
    branch: &str,
    base: &str,
    title: &str,
    draft: bool,
) -> Result<Vec<String>, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("A title is required".into());
    }
    if !valid_ref(base) || !valid_ref(branch) {
        return Err("The base or head branch is not valid".into());
    }
    let mut argv: Vec<String> = [
        "pr",
        "create",
        "--base",
        base,
        "--head",
        branch,
        "--title",
        title,
        "--body-file",
        "-",
    ]
    .map(String::from)
    .to_vec();
    if draft {
        argv.push("--draft".into());
    }
    argv.extend(["-R".into(), format!("{}/{}", repo.owner, repo.name)]);
    Ok(argv)
}

/// The number and URL from the output of `gh pr create` (the URL is its last line).
pub(crate) fn parse_created(out: &str) -> Option<Created> {
    let url = out
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.contains("/pull/"))?;
    let number = url.rsplit('/').next()?.parse().ok()?;
    Some(Created {
        number,
        url: url.to_owned(),
    })
}

/// Creates the pull request of the branch of `dir` into `base`, on the provider of `origin`.
#[allow(clippy::too_many_arguments)]
pub fn create<R: Runner, A: AzRunner>(
    client: &Client<R>,
    az: &AzClient<A>,
    dir: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
    home: Option<&Path>,
) -> Result<Created, String> {
    let top = validate(dir, home)?;
    let branch = branch_of(&top).ok_or("HEAD is detached")?;
    if let Provider::AzureDevOps(repo) = Provider::of(&top) {
        let (number, url) = azure_pulls::create(az, &repo, &branch, base, title, body, draft)?;
        return Ok(Created { number, url });
    }
    let repo = repo_of(Path::new(&top)).ok_or("This repository has no GitHub remote")?;
    let argv = create_argv(&repo, &branch, base, title, draft)?;
    let out = client
        .mutate_input(&repo, &argv, body)
        .map_err(|e| match e {
            GhError::Other { message } => message,
            other => format!("{other:?}"),
        })?;
    parse_created(&out).ok_or_else(|| format!("Unexpected answer of gh: {}", out.trim()))
}

/// `gh pr edit` argv that replaces the body of pull request `number` (the body on stdin).
pub fn edit_body_argv(repo: &Repo, number: u64) -> Vec<String> {
    let mut argv: Vec<String> = ["pr", "edit", &number.to_string(), "--body-file", "-"]
        .map(String::from)
        .to_vec();
    argv.extend(["-R".into(), format!("{}/{}", repo.owner, repo.name)]);
    argv
}

/// Replaces the body of pull request `number` of the repository of `dir` (cross-links, #1439).
pub fn update_body<R: Runner>(
    client: &Client<R>,
    dir: &str,
    number: u64,
    body: &str,
    home: Option<&Path>,
) -> Result<(), String> {
    let top = validate(dir, home)?;
    let repo = repo_of(Path::new(&top)).ok_or("This repository has no GitHub remote")?;
    client
        .mutate_input(&repo, &edit_body_argv(&repo, number), body)
        .map(|_| ())
        .map_err(|e| match e {
            GhError::Other { message } => message,
            other => format!("{other:?}"),
        })
}

/// Replaces the body of a pull request of the repository of `dir` (`gh pr edit`, body on stdin).
#[tauri::command]
pub async fn changes_update_pull_request_body(
    client: tauri::State<'_, crate::GithubClient>,
    dir: String,
    number: u64,
    body: String,
) -> Result<(), String> {
    let client = client.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        update_body(&client, &dir, number, &body, crate::home_dir().as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The pull request state of the branch of `dir`.
#[tauri::command]
pub async fn changes_pr_state(
    client: tauri::State<'_, crate::GithubClient>,
    az: tauri::State<'_, crate::AzureClient>,
    dir: String,
) -> Result<PullState, String> {
    let client = client.inner().clone();
    let az = az.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state(&client, &az, &dir, crate::home_dir().as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Drafts title and body of a pull request into `base` with `harness`; `id` is cancelled by
/// `changes_generate_cancel`. Creates nothing.
#[tauri::command]
pub async fn changes_draft_pull_request(
    dir: String,
    harness: String,
    base: String,
    id: String,
) -> Result<Draft, String> {
    let found = crate::commands::settings::get_settings()
        .harnesses
        .into_iter()
        .find(|h| h.id == harness)
        .ok_or_else(|| format!("unknown harness {harness:?}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        tracked(&id, |flag| {
            draft_in(&dir, &found, &base, flag, crate::home_dir().as_deref())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Creates the pull request of the branch of `dir` (`gh pr create`, body on stdin; for Azure
/// DevOps `az repos pr create`).
#[tauri::command]
pub async fn changes_create_pull_request(
    client: tauri::State<'_, crate::GithubClient>,
    az: tauri::State<'_, crate::AzureClient>,
    dir: String,
    base: String,
    title: String,
    body: String,
    draft: bool,
) -> Result<Created, String> {
    let client = client.inner().clone();
    let az = az.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        create(
            &client,
            &az,
            &dir,
            &base,
            &title,
            &body,
            draft,
            crate::home_dir().as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Adds and removes reviewers, labels and assignees of a pull request.
#[tauri::command]
pub async fn github_pr_edit(
    client: tauri::State<'_, crate::GithubClient>,
    root: String,
    number: u64,
    edit: crate::github_pulls::PrEdit,
) -> Result<(), GhError> {
    let client = client.inner().clone();
    let root = crate::github_pulls::expand_home(&root, crate::home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        crate::github_pulls::run_edit(&client, &root, number, &edit)
    })
    .await
    .map_err(|e| GhError::Other {
        message: e.to_string(),
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> Repo {
        Repo {
            host: "github.com".into(),
            owner: "o".into(),
            name: "n".into(),
        }
    }

    #[test]
    fn create_argv_has_the_body_on_stdin_and_no_force() {
        let a = create_argv(&repo(), "feat/x", "release/next", " Title ", false).unwrap();
        assert_eq!(
            a,
            [
                "pr",
                "create",
                "--base",
                "release/next",
                "--head",
                "feat/x",
                "--title",
                "Title",
                "--body-file",
                "-",
                "-R",
                "o/n"
            ]
        );
        assert!(!a.iter().any(|s| s.contains("force")));
        let d = create_argv(&repo(), "feat/x", "main", "t", true).unwrap();
        assert!(d.contains(&"--draft".to_owned()));
    }

    #[test]
    fn edit_body_argv_has_the_body_on_stdin() {
        assert_eq!(
            edit_body_argv(&repo(), 7),
            ["pr", "edit", "7", "--body-file", "-", "-R", "o/n"]
        );
    }

    #[test]
    fn create_argv_stacks_on_the_chosen_head_branch() {
        let a = create_argv(&repo(), "feat/top", "feat/lower", "T", false).unwrap();
        let at = a.iter().position(|x| x == "--base").unwrap();
        assert_eq!(a[at + 1], "feat/lower");
    }

    #[test]
    fn the_open_pull_request_carries_its_base() {
        let open = parse_open(r#"[{"number":5,"url":"u","baseRefName":"feat/lower"}]"#)
            .unwrap()
            .unwrap();
        assert_eq!(open.base.as_deref(), Some("feat/lower"));
    }

    #[test]
    fn create_argv_refuses_a_blank_title_and_option_like_branches() {
        assert!(create_argv(&repo(), "b", "main", "  ", false).is_err());
        assert!(create_argv(&repo(), "b", "--web", "t", false).is_err());
        assert!(create_argv(&repo(), "-x", "main", "t", false).is_err());
    }

    #[test]
    fn splits_a_reply_into_title_and_body() {
        let d = split_draft("```\n# feat(x): add y\n\nWhy.\n\n- a\n```").unwrap();
        assert_eq!(d.title, "feat(x): add y");
        assert_eq!(d.body, "Why.\n\n- a");
        let d = split_draft("fix: z").unwrap();
        assert_eq!((d.title.as_str(), d.body.as_str()), ("fix: z", ""));
        assert!(split_draft("  \n").is_none());
    }

    #[test]
    fn parses_the_url_of_a_created_pull_request() {
        let out = "\nCreating pull request for x into y\n\nhttps://github.com/o/n/pull/42\n";
        assert_eq!(
            parse_created(out),
            Some(Created {
                number: 42,
                url: "https://github.com/o/n/pull/42".into()
            })
        );
        assert_eq!(parse_created("nothing"), None);
    }

    #[test]
    fn parses_the_open_pull_request_of_a_branch() {
        let one = r#"[{"number":7,"url":"https://github.com/o/n/pull/7"}]"#;
        assert_eq!(parse_open(one).unwrap().unwrap().number, 7);
        assert_eq!(parse_open("[]").unwrap(), None);
        assert!(parse_open("nope").is_err());
    }

    #[test]
    fn list_argv_asks_for_open_pull_requests_of_the_head() {
        let a = list_argv(&repo(), "feat/x");
        assert!(a.windows(2).any(|w| w == ["--head", "feat/x"]));
        assert!(a.windows(2).any(|w| w == ["--state", "open"]));
    }

    /// A fake `gh`: answers in order, records argv; `gh_input` answers the same way.
    struct Gh {
        answers: std::cell::RefCell<Vec<String>>,
        calls: std::cell::RefCell<Vec<Vec<String>>>,
    }

    impl Runner for &Gh {
        fn gh(&self, args: &[String]) -> std::io::Result<crate::github::Output> {
            self.calls.borrow_mut().push(args.to_vec());
            Ok(crate::github::Output {
                code: Some(0),
                stdout: self.answers.borrow_mut().remove(0),
                stderr: String::new(),
            })
        }
        fn gh_input(&self, args: &[String], _: &str) -> std::io::Result<crate::github::Output> {
            self.gh(args)
        }
        fn now(&self) -> std::time::Duration {
            std::time::Duration::from_secs(1)
        }
    }

    fn gh(answers: &[&str]) -> Gh {
        Gh {
            answers: std::cell::RefCell::new(answers.iter().map(|s| (*s).to_owned()).collect()),
            calls: std::cell::RefCell::new(vec![]),
        }
    }

    /// A repository with `origin` at `url`, on branch `feat/x`, pushed (`origin/feat/x` exists).
    fn checkout(url: &str) -> crate::test_dir::TestDir {
        let dir = crate::test_dir::TestDir::new("poimen-pr-");
        let git = |args: &[&str]| {
            let out = crate::gui_path::command("git")
                .arg("-C")
                .arg(&*dir)
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.name", "t"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["remote", "add", "origin", url]);
        git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        git(&["update-ref", "refs/remotes/origin/release/next", "HEAD"]);
        git(&["checkout", "-q", "-b", "feat/x"]);
        git(&["update-ref", "refs/remotes/origin/feat/x", "HEAD"]);
        dir
    }

    const AZURE: &str = "https://dev.azure.com/acme/FLEX%20Business/_git/web";

    #[test]
    fn an_azure_devops_origin_goes_through_az_and_never_gh() {
        use crate::azure_pulls::tests::{fake, ok};
        let dir = checkout(AZURE);
        let top = dir.to_str().unwrap();
        let cache = crate::test_dir::TestDir::new("poimen-pr-cache-");
        let g = gh(&[]);
        let client = Client::new(&g, cache.to_path_buf());
        let list = r#"[{"pullRequestId": 41, "status": "active"}]"#;
        let created = r#"{"pullRequestId": 42}"#;
        let a = fake(vec![ok(list), ok(created)]);
        let az = AzClient::new(&a);
        let s = state(&client, &az, top, None).unwrap();
        assert_eq!(s.provider, "azure-devops");
        assert_eq!((s.branch.as_deref(), s.pushed), (Some("feat/x"), true));
        assert_eq!(s.existing.unwrap().number, 41);
        assert_eq!(s.error, None);
        let c = create(
            &client,
            &az,
            top,
            "release/next",
            "feat: y",
            "b",
            false,
            None,
        )
        .unwrap();
        assert_eq!(
            c.url,
            "https://dev.azure.com/acme/FLEX%20Business/_git/web/pullrequest/42"
        );
        let calls = a.calls.borrow();
        assert_eq!(&calls[1][..3], ["repos", "pr", "create"]);
        assert!(
            calls[1]
                .windows(2)
                .any(|w| w == ["--source-branch", "feat/x"])
        );
        assert!(
            calls[1]
                .windows(2)
                .any(|w| w == ["--target-branch", "release/next"])
        );
        assert!(g.calls.borrow().is_empty());
    }

    #[test]
    fn a_missing_az_is_the_state_error_with_its_fix() {
        use crate::azure_pulls::tests::fake;
        let dir = checkout(AZURE);
        let cache = crate::test_dir::TestDir::new("poimen-pr-cache-");
        let g = gh(&[]);
        let client = Client::new(&g, cache.to_path_buf());
        let a = fake(vec![
            Err(std::io::ErrorKind::NotFound.into()),
            Err(std::io::ErrorKind::NotFound.into()),
        ]);
        let az = AzClient::new(&a);
        let s = state(&client, &az, dir.to_str().unwrap(), None).unwrap();
        assert_eq!((s.provider, s.existing), ("azure-devops", None));
        assert!(s.error.unwrap().contains("https://aka.ms/installazurecli"));
        let err = create(
            &client,
            &az,
            dir.to_str().unwrap(),
            "main",
            "t",
            "",
            false,
            None,
        )
        .unwrap_err();
        assert!(err.contains("az"), "{err}");
    }

    #[test]
    fn a_github_origin_goes_through_gh_and_never_az() {
        use crate::azure_pulls::tests::fake;
        let dir = checkout("https://github.com/o/n.git");
        let top = dir.to_str().unwrap();
        let cache = crate::test_dir::TestDir::new("poimen-pr-cache-");
        let g = gh(&[
            r#"[{"number":7,"url":"https://github.com/o/n/pull/7","baseRefName":"feat/lower"}]"#,
            r#"[{"number":6,"headRefName":"feat/lower","isCrossRepository":false},{"number":7,"headRefName":"feat/x","isCrossRepository":false}]"#,
            "https://github.com/o/n/pull/8\n",
        ]);
        let client = Client::new(&g, cache.to_path_buf());
        let a = fake(vec![]);
        let az = AzClient::new(&a);
        let s = state(&client, &az, top, None).unwrap();
        assert_eq!(s.stack_base.as_deref(), Some("feat/lower"));
        assert_eq!(
            s.stack_bases,
            vec![StackBase {
                number: 6,
                branch: "feat/lower".into()
            }]
        );
        assert_eq!((s.provider, s.existing.unwrap().number), ("github", 7));
        let c = create(&client, &az, top, "release/next", "t", "b", false, None).unwrap();
        assert_eq!(c.number, 8);
        assert_eq!(&g.calls.borrow()[2][..2], ["pr", "create"]);
        assert!(a.calls.borrow().is_empty());
    }

    #[test]
    fn valid_ref_rejects_options_and_spaces() {
        assert!(valid_ref("release/next"));
        assert!(!valid_ref("-x"));
        assert!(!valid_ref("a b"));
        assert!(!valid_ref("a..b"));
        assert!(!valid_ref(""));
    }
}

/// The failed log of one check of a pull request's head commit (`gh run view --log-failed`).
#[tauri::command]
pub async fn github_check_log(
    client: tauri::State<'_, crate::GithubClient>,
    root: String,
    url: String,
) -> Result<String, GhError> {
    let client = client.inner().clone();
    let root = crate::github_pulls::expand_home(&root, crate::home_dir().as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        let repo =
            poimen_core::github::repo_of(std::path::Path::new(&root)).ok_or(GhError::NotFound)?;
        poimen_core::check_log::check_log(&client, &repo, &url)
    })
    .await
    .map_err(|e| GhError::Other {
        message: e.to_string(),
    })?
}
