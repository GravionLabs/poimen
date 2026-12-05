use super::*;
use serde_json::json;

fn parsed(v: Value) -> (Vec<RepoGroup>, Vec<String>) {
    let mut w = Vec::new();
    let g = parse(&v, &mut w);
    (g, w)
}

#[test]
fn parses_groups_in_file_order() {
    let (g, w) = parsed(json!([
        { "name": "api", "repos": ["acme/api", "acme/web"] },
        { "name": "empty" }
    ]));
    assert!(w.is_empty());
    assert_eq!(g[0].repos, ["acme/api", "acme/web"]);
    assert_eq!(g[1].repos, Vec::<String>::new());
}

#[test]
fn a_repository_may_be_in_several_groups_but_listed_once_in_one() {
    let (g, w) = parsed(json!([
        { "name": "a", "repos": ["acme/api", "acme/api"] },
        { "name": "b", "repos": ["acme/api"] }
    ]));
    assert!(w.is_empty());
    assert_eq!(g[0].repos, ["acme/api"]);
    assert_eq!(g[1].repos, ["acme/api"]);
}

#[test]
fn an_entry_that_is_not_owner_repo_is_kept_with_a_warning() {
    let (g, w) = parsed(json!([{ "name": "a", "repos": ["acme/api", "nonsense"] }]));
    assert_eq!(g[0].repos, ["acme/api", "nonsense"]);
    assert_eq!(w.len(), 1);
    assert!(w[0].contains("repoGroups[0].repos[1]"));
}

#[test]
fn invalid_groups_warn_and_the_rest_loads() {
    let (g, w) = parsed(json!([
        "text",
        { "repos": [] },
        { "name": "  ", "repos": [] },
        { "name": "x", "repos": "acme/api" },
        { "name": "x", "repos": [1] },
        { "name": "ok", "repos": [] },
        { "name": "ok", "repos": [] }
    ]));
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].name, "ok");
    assert_eq!(w.len(), 6);
}

#[test]
fn a_value_that_is_not_a_list_warns() {
    let (g, w) = parsed(json!({ "name": "a" }));
    assert!(g.is_empty());
    assert_eq!(w.len(), 1);
}

#[test]
fn set_text_writes_the_key_and_keeps_the_rest() {
    let text = "{\n  // keep\n  \"theme\": \"dark\"\n}\n";
    let out = set_text(text, &json!([{ "name": "a", "repos": ["acme/api"] }])).unwrap();
    assert!(out.contains("// keep"));
    assert!(out.contains("\"theme\""));
    assert!(out.contains("repoGroups"));
    assert!(out.contains("acme/api"));
}

#[test]
fn set_text_keeps_an_unknown_entry_but_refuses_a_broken_structure() {
    let ok = set_text(
        "{}",
        &json!([{ "name": "a", "repos": ["gone", "acme/missing"] }]),
    )
    .unwrap();
    assert!(ok.contains("gone"));
    assert!(set_text("{}", &json!([{ "name": "", "repos": [] }])).is_err());
    assert!(
        set_text(
            "{}",
            &json!([{ "name": "a", "repos": [] }, { "name": "a", "repos": [] }])
        )
        .is_err()
    );
}

#[test]
fn scan_lists_the_repositories_one_level_down_sorted() {
    let dir = std::env::temp_dir().join(format!("poimen-repo-groups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["beta/.git", "Alpha/.git", "plain", "beta/deep/.git"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("file"), "x").unwrap();
    let found = scan(&dir, |p| {
        (p.file_name().unwrap() == "beta").then(|| "acme/beta".to_owned())
    });
    let names: Vec<_> = found.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "beta"]);
    assert_eq!(found[0].repo, None);
    assert_eq!(found[1].repo.as_deref(), Some("acme/beta"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn is_slug_accepts_owner_repo_only() {
    assert!(is_slug("acme/api.v2"));
    for bad in ["acme", "acme/", "/api", "a/b/c", "a/..", "a b/c"] {
        assert!(!is_slug(bad), "{bad}");
    }
}
