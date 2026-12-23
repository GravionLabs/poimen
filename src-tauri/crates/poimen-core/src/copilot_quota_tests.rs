use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};

use serde_json::json;

use super::*;
use crate::github::Output;

/// The shape of a real answer without its account fields; the premium numbers are made up.
const ANSWER: &str = include_str!("../fixtures/copilot-user.json");

/// [`ANSWER`] with `change` applied to it.
fn changed(change: impl FnOnce(&mut Value)) -> Result<Vec<Window>, String> {
    let mut value: Value = serde_json::from_str(ANSWER).unwrap();
    change(&mut value);
    parse(&value.to_string())
}

fn quota(value: &mut Value) -> &mut serde_json::Map<String, Value> {
    value["quota_snapshots"]["premium_interactions"]
        .as_object_mut()
        .unwrap()
}

#[test]
fn a_recorded_answer_is_the_monthly_window() {
    assert_eq!(
        parse(ANSWER).unwrap(),
        [Window {
            label: "premium".into(),
            used_percent: Some(75.0),
            resets_at: Some("2027-01-01T00:00:00Z".into()),
        }]
    );
}

#[test]
fn overage_is_all_used() {
    let w = changed(|v| quota(v)["remaining"] = json!(-12)).unwrap();
    assert_eq!(w[0].used_percent, Some(100.0));
}

#[test]
fn an_unlimited_quota_has_no_window() {
    let unlimited = changed(|v| quota(v)["unlimited"] = json!(true));
    assert_eq!(unlimited, Ok(vec![]));
}

#[test]
fn a_missing_field_is_an_error() {
    for key in ["unlimited", "entitlement", "remaining"] {
        let result = changed(|v| {
            quota(v).remove(key);
        });
        assert!(result.is_err(), "{key}");
    }
    for key in ["quota_reset_date", "quota_snapshots"] {
        let result = changed(|v| {
            v.as_object_mut().unwrap().remove(key);
        });
        assert!(result.is_err(), "{key}");
    }
    assert!(changed(|v| v["quota_reset_date"] = json!("soon")).is_err());
    assert!(parse("nope").is_err());
    assert!(parse("{}").is_err());
}

#[test]
fn a_plan_without_premium_requests_is_an_error_not_a_used_up_quota() {
    let result = changed(|v| {
        quota(v)["entitlement"] = json!(0);
        quota(v)["remaining"] = json!(0);
    });
    assert_eq!(
        result,
        Err("the Copilot plan has no premium request quota".into())
    );
}

struct Gh(Result<(i32, &'static str), io::ErrorKind>);

impl Runner for Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        assert_eq!(args, ["auth", "token", "--hostname", "github.com"]);
        let (code, stdout) = self.0.map_err(io::Error::from)?;
        Ok(Output {
            code: Some(code),
            stdout: stdout.into(),
            stderr: String::new(),
        })
    }
    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

#[test]
fn the_token_comes_from_gh_and_no_login_is_an_error() {
    assert_eq!(token_from(&Gh(Ok((0, "tok\n")))), Ok("tok".into()));
    assert!(token_from(&Gh(Ok((1, "")))).is_err());
    assert!(token_from(&Gh(Ok((0, "\n")))).is_err());
    assert_eq!(
        token_from(&Gh(Err(io::ErrorKind::NotFound))),
        Err("gh is not installed".into())
    );
}

struct Fake(Result<&'static str, &'static str>);

impl Source for Fake {
    fn token(&self) -> Result<String, String> {
        Ok("tok".into())
    }
    fn fetch(&self, token: &str) -> Result<String, String> {
        assert_eq!(token, "tok");
        self.0.map(str::to_owned).map_err(str::to_owned)
    }
}

#[test]
fn the_windows_are_those_of_the_answer_and_a_failed_request_is_its_error() {
    let ask = |fake| windows(&fake, &TokenCache::default(), Instant::now());
    assert_eq!(ask(Fake(Ok(ANSWER))).unwrap().len(), 1);
    assert_eq!(ask(Fake(Err("429"))), Err("429".into()));
}

/// `gh` that hands out `tok1`, `tok2`, … and counts the reads.
#[derive(Default)]
struct CountingGh(Cell<u32>);

impl Runner for CountingGh {
    fn gh(&self, _: &[String]) -> io::Result<Output> {
        self.0.set(self.0.get() + 1);
        Ok(Output {
            code: Some(0),
            stdout: format!("tok{}\n", self.0.get()),
            stderr: String::new(),
        })
    }
    fn now(&self) -> Duration {
        Duration::ZERO
    }
}

/// The token of [`CountingGh`]; each request takes the next of `answers` (then [`ANSWER`]) and
/// notes its token.
#[derive(Default)]
struct Polled {
    gh: CountingGh,
    answers: RefCell<VecDeque<Result<&'static str, &'static str>>>,
    sent: RefCell<Vec<String>>,
}

impl Source for Polled {
    fn token(&self) -> Result<String, String> {
        token_from(&self.gh)
    }
    fn fetch(&self, token: &str) -> Result<String, String> {
        self.sent.borrow_mut().push(token.to_owned());
        let next = self.answers.borrow_mut().pop_front();
        next.unwrap_or(Ok(ANSWER))
            .map(str::to_owned)
            .map_err(str::to_owned)
    }
}

const UNAUTHORIZED: &str =
    "the usage request failed: curl: (22) The requested URL returned error: 401";

#[test]
fn the_token_is_read_once_for_the_polls_of_an_hour_and_again_after_it() {
    let source = Polled::default();
    let cache = TokenCache::default();
    let start = Instant::now();
    let poll = |after| windows(&source, &cache, start + after).unwrap();
    poll(Duration::ZERO);
    poll(TOKEN_TTL - Duration::from_secs(1));
    assert_eq!(source.gh.0.get(), 1);
    poll(TOKEN_TTL);
    assert_eq!(*source.sent.borrow(), ["tok1", "tok1", "tok2"]);
}

#[test]
fn a_401_reads_the_token_again_and_retries_once() {
    let source = Polled::default();
    let cache = TokenCache::default();
    let now = Instant::now();
    windows(&source, &cache, now).unwrap();
    source.answers.borrow_mut().push_back(Err(UNAUTHORIZED));
    assert_eq!(windows(&source, &cache, now).unwrap().len(), 1);
    assert_eq!(*source.sent.borrow(), ["tok1", "tok1", "tok2"]);

    source.answers.borrow_mut().extend([Err(UNAUTHORIZED); 2]);
    assert_eq!(windows(&source, &cache, now), Err(UNAUTHORIZED.into()));
    assert_eq!(source.sent.borrow().len(), 5);
    assert_eq!(source.gh.0.get(), 3);
}

#[test]
fn another_failure_keeps_the_token_and_is_not_retried() {
    let source = Polled::default();
    source.answers.borrow_mut().push_back(Err("429"));
    let cache = TokenCache::default();
    let now = Instant::now();
    assert_eq!(windows(&source, &cache, now), Err("429".into()));
    windows(&source, &cache, now).unwrap();
    assert_eq!(*source.sent.borrow(), ["tok1", "tok1"]);
}
