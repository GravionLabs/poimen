use std::io;
use std::time::Duration;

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
    assert_eq!(windows(&Fake(Ok(ANSWER))).unwrap().len(), 1);
    assert_eq!(windows(&Fake(Err("429"))), Err("429".into()));
}
