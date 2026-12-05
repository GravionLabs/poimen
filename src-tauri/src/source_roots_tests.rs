use super::*;
use serde_json::json;

fn entry(path: &str, provider: &str, url: &str) -> Value {
    json!({ "path": path, "provider": provider, "url": url })
}

fn root(path: &str) -> SourceRoot {
    SourceRoot {
        path: path.into(),
        provider: "github".into(),
        url: "https://github.com/acme".into(),
    }
}

fn parsed(v: Value) -> (Vec<SourceRoot>, Vec<String>) {
    let mut w = Vec::new();
    let r = parse_with(&v, &mut w, Some(Path::new("/home/me")), false);
    (r, w)
}

fn url_of(provider: &str, url: &str) -> Result<String, String> {
    normalize_url(provider, url)
}

#[test]
fn github_owner_url() {
    assert_eq!(
        url_of("github", "https://github.com/acme").unwrap(),
        "https://github.com/acme"
    );
    assert_eq!(
        url_of("github", "https://github.com/acme/").unwrap(),
        "https://github.com/acme"
    );
    assert_eq!(
        url_of("github", "git@github.com:acme").unwrap(),
        "https://github.com/acme"
    );
}

#[test]
fn github_rejects_other_shapes() {
    for url in [
        "https://github.com",
        "https://github.com/acme/web",
        "https://dev.azure.com/acme/Shop",
        "acme",
        "",
    ] {
        assert!(url_of("github", url).is_err(), "{url}");
    }
}

#[test]
fn azure_https_url() {
    assert_eq!(
        url_of("azure-devops", "https://dev.azure.com/acme/Shop").unwrap(),
        "https://dev.azure.com/acme/Shop"
    );
    assert_eq!(
        url_of("azure-devops", "https://acme@dev.azure.com/acme/Shop/").unwrap(),
        "https://dev.azure.com/acme/Shop"
    );
}

#[test]
fn azure_percent_encoded_project_is_kept_encoded() {
    for url in [
        "https://dev.azure.com/acme/FLEX%20Business",
        "https://dev.azure.com/acme/FLEX Business",
    ] {
        assert_eq!(
            url_of("azure-devops", url).unwrap(),
            "https://dev.azure.com/acme/FLEX%20Business"
        );
    }
}

#[test]
fn azure_legacy_and_ssh_forms_are_stored_as_dev_azure_com() {
    for url in [
        "https://acme.visualstudio.com/Shop",
        "https://acme.visualstudio.com/DefaultCollection/Shop",
        "git@ssh.dev.azure.com:v3/acme/Shop",
        "ssh://git@ssh.dev.azure.com/v3/acme/Shop",
        "acme@vs-ssh.visualstudio.com:v3/acme/Shop",
    ] {
        assert_eq!(
            url_of("azure-devops", url).unwrap(),
            "https://dev.azure.com/acme/Shop",
            "{url}"
        );
    }
}

#[test]
fn azure_rejects_other_shapes() {
    for url in [
        "https://dev.azure.com/acme",
        "https://dev.azure.com/acme/Shop/_git/web",
        "https://github.com/acme",
        "https://example.com/acme/Shop",
    ] {
        assert!(url_of("azure-devops", url).is_err(), "{url}");
    }
}

#[test]
fn unknown_provider_is_rejected() {
    assert!(url_of("gitlab", "https://gitlab.com/acme").is_err());
    let (r, w) = parsed(json!([entry("/src", "gitlab", "https://gitlab.com/acme")]));
    assert!(r.is_empty());
    assert!(w[0].contains("unknown provider"), "{w:?}");
}

#[test]
fn a_url_of_the_other_provider_is_rejected() {
    let (r, w) = parsed(json!([entry(
        "/src",
        "github",
        "https://dev.azure.com/acme/Shop"
    )]));
    assert!(r.is_empty());
    assert_eq!(w.len(), 1);
}

#[test]
fn a_relative_path_is_rejected_and_tilde_is_accepted() {
    let (r, w) = parsed(json!([
        entry("src/acme", "github", "https://github.com/acme"),
        entry("~/src/acme", "github", "https://github.com/acme"),
        entry("~", "github", "https://github.com/acme"),
        entry("~acme", "github", "https://github.com/acme"),
    ]));
    assert_eq!(r.len(), 2);
    assert_eq!(w.len(), 2, "{w:?}");
}

#[test]
fn two_roots_with_one_path_keep_the_first() {
    let (r, w) = parsed(json!([
        entry("/src/acme", "github", "https://github.com/acme"),
        entry("/src/acme/", "github", "https://github.com/other"),
        entry("/home/me/x", "github", "https://github.com/acme"),
        entry("~/x", "github", "https://github.com/acme"),
    ]));
    assert_eq!(r.len(), 2);
    assert_eq!(w.len(), 2, "{w:?}");
    assert_eq!(r[0].url, "https://github.com/acme");
}

#[test]
fn a_non_list_and_a_non_object_warn() {
    let (r, w) = parsed(json!({}));
    assert!(r.is_empty() && w.len() == 1);
    let (r, w) = parsed(json!(["x", { "path": "/a" }]));
    assert!(r.is_empty() && w.len() == 2);
}

#[test]
fn root_of_matches_by_segments() {
    let roots = [root("/src/rwe")];
    let home = Some(Path::new("/home/me"));
    let of = |d: &str| root_of_with(Path::new(d), &roots, home, false).is_some();
    assert!(of("/src/rwe"));
    assert!(of("/src/rwe/api/deep"));
    assert!(!of("/src/rwe2"));
    assert!(!of("/src/rwe2/api"));
    assert!(!of("/src"));
}

#[test]
fn root_of_takes_the_longest_match_and_expands_home() {
    let roots = [root("/src"), root("~/src/acme"), root("/src/acme/web")];
    let home = Some(Path::new("/home/me"));
    let found = |d: &str| root_of_with(Path::new(d), &roots, home, false).map(|r| r.path.clone());
    assert_eq!(found("/src/acme/web/x").as_deref(), Some("/src/acme/web"));
    assert_eq!(found("/src/other").as_deref(), Some("/src"));
    assert_eq!(
        found("/home/me/src/acme/api").as_deref(),
        Some("~/src/acme")
    );
    assert_eq!(found("/elsewhere"), None);
}

#[test]
fn root_of_follows_the_case_rules() {
    let roots = [root("/Src/Acme")];
    let dir = Path::new("/src/acme/api");
    assert!(root_of_with(dir, &roots, None, false).is_none());
    assert!(root_of_with(dir, &roots, None, true).is_some());
}

#[test]
fn set_text_writes_normalized_roots_and_keeps_other_keys() {
    let text = "{\n  // mine\n  \"theme\": \"dark\"\n}";
    let out = set_text(
        text,
        &json!([entry(
            "~/src/acme",
            "azure-devops",
            "https://acme.visualstudio.com/Shop"
        )]),
    )
    .unwrap();
    assert!(out.contains("// mine"));
    assert!(out.contains("\"theme\""));
    assert!(out.contains("https://dev.azure.com/acme/Shop"), "{out}");
}

#[test]
fn set_text_rejects_an_invalid_list() {
    let bad = json!([entry("rel", "github", "https://github.com/acme")]);
    assert!(
        set_text("{}", &bad)
            .unwrap_err()
            .starts_with("sourceRoots:")
    );
    assert!(
        set_text(
            "{}",
            &json!([
                entry("/a", "github", "https://github.com/a"),
                entry("/a", "github", "https://github.com/b")
            ])
        )
        .is_err()
    );
}

#[test]
fn settings_export_leaves_out_source_roots() {
    let text = r#"{ "theme": "dark", "sourceRoots": [{ "path": "/src", "provider": "github", "url": "https://github.com/acme" }] }"#;
    let out = crate::settings_transfer::export_text(Some(text)).unwrap();
    let out: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(out, json!({ "theme": "dark" }));
}
