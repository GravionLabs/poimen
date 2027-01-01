use std::sync::Mutex;

use serde_json::json;

use super::*;

/// Answers one text and records the asked addresses.
struct Fake {
    answer: Result<String, String>,
    asked: Mutex<Vec<String>>,
}

impl Fake {
    fn new(answer: Result<String, String>) -> Self {
        Fake {
            answer,
            asked: Mutex::new(Vec::new()),
        }
    }
}

impl Fetch for Fake {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.asked.lock().unwrap().push(url.to_owned());
        self.answer.clone().map(String::into_bytes)
    }
}

fn releases() -> String {
    let body =
        "# Changelog\r\n\r\n---\r\n\r\n## [1.2.0] — 2026-12-01\r\n\r\n### Features\r\n- two\r\n";
    json!([
        { "tag_name": "v1.9.0", "body": "nine" },
        { "tag_name": "v1.10.0", "body": null },
        { "tag_name": "v1.2.0", "body": body },
        { "tag_name": "v2.0.0", "draft": true, "body": "draft" },
        { "tag_name": "v1.11.0", "prerelease": true, "body": "pre" },
        { "tag_name": "v1.12.0-rc.1", "body": "rc" },
        { "tag_name": "nightly", "body": "no version" },
    ])
    .to_string()
}

fn versions(since: Option<&str>) -> Vec<String> {
    let notes = read(&Fake::new(Ok(releases())), since).unwrap();
    notes.into_iter().map(|n| n.version).collect()
}

#[test]
fn lists_published_versions_newest_first() {
    assert_eq!(versions(None), ["1.10.0", "1.9.0", "1.2.0"]);
}

#[test]
fn since_keeps_only_newer_versions() {
    assert_eq!(versions(Some("1.9.0")), ["1.10.0"]);
    assert_eq!(versions(Some("v1.2.0")), ["1.10.0", "1.9.0"]);
    assert_eq!(versions(Some("1.9.0-rc.1")), ["1.10.0", "1.9.0"]);
    assert!(versions(Some("1.10.0")).is_empty());
}

#[test]
fn cuts_the_changelog_header_up_to_the_version_heading() {
    let notes = read(&Fake::new(Ok(releases())), None).unwrap();
    assert_eq!(notes[2].notes, "### Features\r\n- two");
    assert_eq!(notes[1].notes, "nine");
    assert_eq!(notes[0].notes, "");
}

#[test]
fn asks_the_releases_of_poimen() {
    let fake = Fake::new(Ok("[]".to_owned()));
    assert!(read(&fake, None).unwrap().is_empty());
    assert_eq!(
        *fake.asked.lock().unwrap(),
        ["https://api.github.com/repos/GravionLabs/poimen/releases?per_page=30"]
    );
}

#[test]
fn a_failed_request_and_an_unreadable_answer_are_errors() {
    let offline = Fake::new(Err("offline".to_owned()));
    assert_eq!(read(&offline, None), Err("offline".to_owned()));
    for answer in [r#"{"message":"API rate limit exceeded"}"#, "<html>", ""] {
        assert!(
            read(&Fake::new(Ok(answer.to_owned())), None).is_err(),
            "{answer}"
        );
    }
}
