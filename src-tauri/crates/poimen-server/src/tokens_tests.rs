//! The token rules as values: values, owners, TTLs and refusals. The time is an argument, so no
//! test sleeps.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::tokens::{Tokens, check_report};

fn changes(pairs: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.map(str::to_owned)))
        .collect()
}

fn visible(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn a_value_is_set_replaced_and_removed() {
    let now = Instant::now();
    let mut tokens = Tokens::default();
    assert!(tokens.report(now, "s", changes(&[("a", Some("1"))]), None));
    assert_eq!(tokens.visible(), visible(&[("a", "1")]));
    assert!(tokens.report(now, "s", changes(&[("a", Some("2"))]), None));
    assert_eq!(tokens.visible(), visible(&[("a", "2")]));
    assert!(tokens.report(now, "s", changes(&[("a", None)]), None));
    assert!(tokens.visible().is_empty());
}

#[test]
fn an_unchanged_value_or_a_removal_of_nothing_changes_no_visible_token() {
    let now = Instant::now();
    let mut tokens = Tokens::default();
    tokens.report(now, "s", changes(&[("a", Some("1"))]), None);
    assert!(!tokens.report(now, "s", changes(&[("a", Some("1"))]), None));
    assert!(!tokens.report(now, "s", changes(&[("b", None)]), None));
    assert_eq!(tokens.visible(), visible(&[("a", "1")]));
}

#[test]
fn a_token_that_changes_its_owner_or_ttl_keeps_its_visible_value() {
    let now = Instant::now();
    let mut tokens = Tokens::default();
    tokens.report(now, "a-source", changes(&[("x", Some("1"))]), None);
    assert!(!tokens.report(now, "b-source", changes(&[("x", Some("1"))]), Some(60)));
    assert_eq!(tokens.owned()[0].source, "b-source");
    assert_eq!(
        tokens.owned()[0].expires,
        Some(now + Duration::from_secs(60))
    );
    // The old owner no longer owns it, so clearing it removes nothing.
    assert_eq!(tokens.clear("a-source"), 0);
    assert_eq!(tokens.clear("b-source"), 1);
    assert!(tokens.visible().is_empty());
}

#[test]
fn a_ttl_ends_only_the_tokens_of_its_report() {
    let now = Instant::now();
    let mut tokens = Tokens::default();
    tokens.report(now, "s", changes(&[("keep", Some("k"))]), None);
    assert!(tokens.report(now, "s", changes(&[("temp", Some("t"))]), Some(1)));
    assert_eq!(tokens.visible(), visible(&[("keep", "k"), ("temp", "t")]));
    assert!(!tokens.expire(now + Duration::from_millis(999)));
    assert!(tokens.expire(now + Duration::from_secs(1)));
    assert_eq!(tokens.visible(), visible(&[("keep", "k")]));
}

#[test]
fn clearing_a_source_leaves_the_tokens_of_others() {
    let now = Instant::now();
    let mut tokens = Tokens::default();
    tokens.report(
        now,
        "one",
        changes(&[("a", Some("1")), ("b", Some("2"))]),
        None,
    );
    tokens.report(now, "two", changes(&[("c", Some("3"))]), None);
    assert_eq!(tokens.clear("one"), 2);
    assert_eq!(tokens.visible(), visible(&[("c", "3")]));
    assert_eq!(tokens.clear("one"), 0);
    // A later report by another source takes the token over; clearing the old owner keeps it.
    tokens.report(now, "one", changes(&[("c", Some("4"))]), None);
    assert_eq!(tokens.clear("two"), 0);
    assert_eq!(tokens.visible(), visible(&[("c", "4")]));
}

#[test]
fn an_empty_or_blank_source_is_refused() {
    let tokens = changes(&[("a", Some("1"))]);
    let refused = Err("source must not be empty".to_owned());
    assert_eq!(check_report("", &tokens, None), refused);
    assert_eq!(check_report("  ", &tokens, None), refused);
}

#[test]
fn more_than_sixteen_tokens_are_refused_and_sixteen_are_accepted() {
    let of = |n: usize| -> BTreeMap<String, Option<String>> {
        (0..n)
            .map(|i| (format!("k{i}"), Some("v".to_owned())))
            .collect()
    };
    assert_eq!(
        check_report("s", &of(17), None),
        Err("at most 16 tokens per report".to_owned())
    );
    assert_eq!(check_report("s", &of(16), None), Ok(()));
}

#[test]
fn an_invalid_token_name_is_refused() {
    let refused = |name: &str| check_report("s", &changes(&[(name, Some("x"))]), None);
    assert_eq!(
        refused("bad name"),
        Err("invalid token name \"bad name\": 1 to 32 ASCII letters, digits, _ or -".to_owned())
    );
    assert_eq!(
        refused(""),
        Err("invalid token name \"\": 1 to 32 ASCII letters, digits, _ or -".to_owned())
    );
    let long = refused(&"a".repeat(33)).unwrap_err();
    assert!(long.starts_with("invalid token name"), "{long}");
    assert!(
        long.ends_with(": 1 to 32 ASCII letters, digits, _ or -"),
        "{long}"
    );
    assert_eq!(refused(&"a".repeat(32)), Ok(()));
    assert_eq!(refused("deliver-step_2"), Ok(()));
}

#[test]
fn a_zero_ttl_is_refused_and_one_second_is_accepted() {
    let tokens = changes(&[("a", Some("1"))]);
    assert_eq!(
        check_report("s", &tokens, Some(0)),
        Err("ttl_s must be above 0".to_owned())
    );
    assert_eq!(check_report("s", &tokens, Some(1)), Ok(()));
}
