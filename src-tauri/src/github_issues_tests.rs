use super::*;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/github-issues.json")).unwrap()
}

#[test]
fn parses_issues_with_labels_parent_and_linked_prs() {
    let (issues, next) = parse_page(&fixture()).unwrap();
    assert_eq!(next, None);
    assert_eq!(issues.len(), 3);
    let epic = &issues[0];
    assert_eq!(epic.milestone.as_deref(), Some("1.0.0"));
    assert_eq!((epic.sub_total, epic.sub_completed), (2, 1));
    let pbi = &issues[1];
    assert_eq!(pbi.labels, vec!["pbi", "needs-refinement"]);
    assert_eq!(pbi.assignees, vec!["jkaufmann"]);
    assert_eq!(
        pbi.parent,
        Some(Parent {
            number: 10,
            repo: "o/n".into()
        })
    );
    assert_eq!(pbi.prs.len(), 2);
    assert_eq!(pbi.prs[0].state, "MERGED");
    assert_eq!(pbi.prs[0].checks.state, "passing");
    assert_eq!(pbi.prs[1].checks.state, "none");
}

#[test]
fn open_blockers_are_listed_and_closed_ones_are_not() {
    let (issues, _) = parse_page(&fixture()).unwrap();
    assert_eq!(issues[1].blocked_by, vec![231]);
    assert!(issues[0].blocked_by.is_empty());
    assert!(issues[2].blocked_by.is_empty());
}

#[test]
fn a_parent_in_another_repository_keeps_its_repository() {
    let (issues, _) = parse_page(&fixture()).unwrap();
    assert_eq!(issues[2].parent.as_ref().unwrap().repo, "o/other");
    assert_eq!(issues[2].sub_total, 0);
}

#[test]
fn the_next_page_cursor_is_read_only_when_there_is_a_next_page() {
    let page = json!({"data":{"repository":{"issues":{
        "pageInfo":{"hasNextPage":true,"endCursor":"abc"},"nodes":[]}}}});
    assert_eq!(parse_page(&page).unwrap().1.as_deref(), Some("abc"));
}

#[test]
fn a_missing_repository_is_an_error() {
    let missing = json!({"data":{"repository":null},"errors":[{"message":"Could not resolve"}]});
    assert_eq!(
        parse_page(&missing).unwrap_err(),
        GhError::Other {
            message: "Could not resolve".into()
        }
    );
}

#[test]
fn branches_match_type_slash_number_dash() {
    assert!(branch_matches("feat/232-github-issues-tree", 232));
    assert!(branch_matches("fix/232-x", 232));
    assert!(!branch_matches("feat/2320-x", 232));
    assert!(!branch_matches("feat/232", 232));
    assert!(!branch_matches("232-x", 232));
    assert!(!branch_matches("a1/232-x", 232));
}

#[test]
fn branch_matches_add_open_pulls_once() {
    let mut issues = parse_page(&fixture()).unwrap().0;
    let pulls_fixture: Value =
        serde_json::from_str(include_str!("../fixtures/github-pulls.json")).unwrap();
    let mut pulls = github_pulls::parse_pulls(&pulls_fixture).unwrap();
    pulls[0].head_ref = "feat/233-other".into();
    pulls[0].number = 500;
    add_branch_matches(&mut issues, &pulls);
    assert_eq!(issues[2].prs.len(), 1);
    assert_eq!(issues[2].prs[0].number, 500);
    assert_eq!(issues[2].prs[0].state, "OPEN");
    add_branch_matches(&mut issues, &pulls);
    assert_eq!(issues[2].prs.len(), 1);
}

#[test]
fn the_query_selects_the_requested_state() {
    assert!(issues_query(false).contains("states: OPEN"));
    assert!(issues_query(true).contains("states: CLOSED"));
}

#[test]
fn the_wire_shape_is_camel_case_with_a_status_tag() {
    let issue = serde_json::to_value(&parse_page(&fixture()).unwrap().0[0]).unwrap();
    assert_eq!(issue["subTotal"], 2);
    let repo = RepoIssues {
        root: "/r".into(),
        repo: "o/n".into(),
        outcome: Outcome::Error {
            error: GhError::NotLoggedIn { host: None },
        },
        as_of: None,
    };
    assert_eq!(
        serde_json::to_value(&repo).unwrap(),
        json!({"root":"/r","repo":"o/n","status":"error","error":{"kind":"not-logged-in"},"asOf":null})
    );
}

fn detail_fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/github-issue-detail.json")).unwrap()
}

#[test]
fn parses_the_issue_detail_fixture() {
    let d = parse_detail(&detail_fixture()).unwrap();
    assert_eq!(d.number, 337);
    assert_eq!(d.author.as_deref(), Some("jkaufmann"));
    assert!(d.body.starts_with("Selecting an issue"));
    assert_eq!(
        (d.state.as_str(), d.state_reason.as_deref()),
        ("CLOSED", Some("COMPLETED"))
    );
    assert_eq!(d.labels, vec!["pbi", "frontend"]);
    assert_eq!(d.assignees, vec!["jkaufmann"]);
    assert_eq!(d.milestone.as_deref(), Some("M2"));
    let parent = d.parent.unwrap();
    assert_eq!(
        (parent.number, parent.repo.as_str()),
        (300, "GravionLabs/poimen")
    );
    let subs: Vec<_> = d
        .sub_issues
        .iter()
        .map(|s| (s.number, s.state.as_str()))
        .collect();
    assert_eq!(subs, vec![(338, "OPEN"), (339, "CLOSED")]);
    assert_eq!(d.pull_requests.len(), 1);
    assert_eq!(d.pull_requests[0].state, "MERGED");
    assert_eq!(d.pull_requests[0].repo, "GravionLabs/poimen");
    assert!(d.viewer_can_update);
    assert_eq!(d.assignable_users, vec!["jkaufmann", "octo"]);
}

#[test]
fn a_bare_issue_parses_with_defaults_and_a_missing_one_is_an_error() {
    let bare = json!({"data":{"repository":{"issue":{"number":5}}}});
    let d = parse_detail(&bare).unwrap();
    assert!(d.parent.is_none() && d.sub_issues.is_empty() && d.pull_requests.is_empty());
    assert_eq!(
        (d.state.as_str(), d.state_reason, d.author),
        ("OPEN", None, None)
    );
    assert!(!d.viewer_can_update);
    let missing = json!({"data":{"repository":{"issue":null}},"errors":[{"message":"Could not resolve to an Issue"}]});
    assert_eq!(
        parse_detail(&missing),
        Err(GhError::Other {
            message: "Could not resolve to an Issue".into()
        })
    );
}

#[test]
fn the_issue_detail_wire_shape_is_camel_case() {
    let v = serde_json::to_value(parse_detail(&detail_fixture()).unwrap()).unwrap();
    assert_eq!(v["stateReason"], "COMPLETED");
    assert_eq!(v["subIssues"][0]["repo"], "GravionLabs/poimen");
    assert_eq!(v["pullRequests"][0]["number"], 540);
    assert_eq!(v["viewerCanUpdate"], true);
}
