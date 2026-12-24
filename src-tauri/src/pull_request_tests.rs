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
        let out = crate::test_env::command("git", &*dir)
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
    assert_eq!(s.pr_base.as_deref(), Some("feat/lower"));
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
fn a_pull_request_into_main_is_diffed_against_main() {
    use crate::azure_pulls::tests::fake;
    let dir = checkout("https://github.com/o/n.git");
    let cache = crate::test_dir::TestDir::new("poimen-pr-cache-");
    let g = gh(&[
        r#"[{"number":7,"url":"https://github.com/o/n/pull/7","baseRefName":"main"}]"#,
        r#"[{"number":7,"headRefName":"feat/x","isCrossRepository":false}]"#,
    ]);
    let client = Client::new(&g, cache.to_path_buf());
    let a = fake(vec![]);
    let az = AzClient::new(&a);
    let s = state(&client, &az, dir.to_str().unwrap(), None).unwrap();
    assert_eq!(s.pr_base.as_deref(), Some("main"));
}

#[test]
fn the_proposed_base_of_a_branch_from_main_is_main() {
    use crate::azure_pulls::tests::fake;
    let dir = checkout("https://github.com/o/n.git");
    let git = |args: &[&str]| {
        let out = crate::test_env::command("git", &*dir)
            .arg("-C")
            .arg(&*dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    };
    git(&["checkout", "-q", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "hotfix"]);
    git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);
    git(&["checkout", "-q", "-b", "fix/y"]);
    let cache = crate::test_dir::TestDir::new("poimen-pr-cache-");
    let g = gh(&[]);
    let client = Client::new(&g, cache.to_path_buf());
    let a = fake(vec![]);
    let az = AzClient::new(&a);
    let s = state(&client, &az, dir.to_str().unwrap(), None).unwrap();
    assert_eq!(s.base.as_deref(), Some("main"));
}

#[test]
fn valid_ref_rejects_options_and_spaces() {
    assert!(valid_ref("release/next"));
    assert!(!valid_ref("-x"));
    assert!(!valid_ref("a b"));
    assert!(!valid_ref("a..b"));
    assert!(!valid_ref(""));
}
