//! `on.schedule` of a gh-aw workflow as the triggers of an agent script (#1890): a cron expression
//! as written, or one of gh-aw's fuzzy forms (`daily`, `weekly on monday around 9am utc+2`,
//! `every 2h`), whose time is picked from a seed so that it stays the same. gh-aw hashes its own
//! seed, so the local time is not the one of the compiled workflow. Times are UTC, as on GitHub
//! Actions, unless a list entry names a `timezone`.

use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const DAY: i64 = 24 * 60;
const DAY_NAMES: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
/// The words a fuzzy schedule starts with; any other `on: <word>` is an event.
const STARTS: [&str; 6] = [
    "daily",
    "hourly",
    "weekly",
    "bi-weekly",
    "tri-weekly",
    "every",
];
const UNSUPPORTED: &str = "is not a schedule poimen knows";

/// The triggers of `on`, the frontmatter value of the workflow file `file`, as the entries
/// `{schedule, timezone}` of an agent script; an entry that cannot be read has an `error`.
/// Empty without `on.schedule`.
pub fn of<V: Serialize, T: DeserializeOwned>(on: Option<&V>, file: &Path) -> Vec<T> {
    let Some(on) = on.and_then(|v| serde_json::to_value(v).ok()) else {
        return Vec::new();
    };
    triggers(&on, &seed(file))
        .into_iter()
        .filter_map(|t| serde_json::from_value(t).ok())
        .collect()
}

/// `<repository directory>/<workflow file>`: the same for the server and the app.
fn seed(file: &Path) -> String {
    let name = |p: Option<&Path>| {
        p.and_then(Path::file_name)
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    format!("{}/{}", name(file.ancestors().nth(3)), name(Some(file)))
}

fn triggers(on: &Value, seed: &str) -> Vec<Value> {
    match on {
        // The shorthand `on: daily`.
        Value::String(s) if first_word(s).is_some_and(|w| STARTS.contains(&w.as_str())) => {
            vec![entry(0, s, None, seed)]
        }
        Value::Object(map) => match map.get("schedule") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .enumerate()
                .map(|(i, item)| match item {
                    Value::Object(o) => entry(
                        i,
                        o.get("cron").and_then(Value::as_str).unwrap_or_default(),
                        o.get("timezone").and_then(Value::as_str),
                        seed,
                    ),
                    other => entry(i, other.as_str().unwrap_or_default(), None, seed),
                })
                .collect(),
            Some(other) => vec![entry(0, other.as_str().unwrap_or_default(), None, seed)],
        },
        _ => Vec::new(),
    }
}

fn first_word(s: &str) -> Option<String> {
    s.split_whitespace().next().map(str::to_lowercase)
}

fn entry(i: usize, written: &str, timezone: Option<&str>, seed: &str) -> Value {
    let words: Vec<String> = written.split_whitespace().map(str::to_lowercase).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let fuzzy = words.first().is_some_and(|w| STARTS.contains(w));
    let cron = if fuzzy {
        let digest = Sha256::digest(format!("{seed}\n{i}\n{}", words.join(" ")));
        let mut random = [0; 8];
        random.copy_from_slice(&digest[..8]);
        cron(&words, u64::from_be_bytes(random), timezone.is_some())
    } else if words.len() == 5 {
        Ok(written.to_owned())
    } else {
        Err(UNSUPPORTED.to_owned())
    };
    let timezone = timezone.unwrap_or("UTC");
    match cron {
        Ok(cron) => json!({ "schedule": cron, "timezone": timezone }),
        Err(e) => json!({
            "schedule": written,
            "timezone": timezone,
            "error": format!("on.schedule {written:?}: {e}"),
        }),
    }
}

/// A time of day in minutes, and the minutes its `utc±h` is ahead of UTC.
#[derive(Clone, Copy)]
struct Time {
    minute: i64,
    offset: Option<i64>,
}

/// `14:00`, `9am`, `noon`, `midnight`, each with an optional `utc+9` or `utc+05:30` after it.
fn time<'a>(words: &'a [&'a str]) -> Option<(Time, &'a [&'a str])> {
    let (first, mut rest) = words.split_first()?;
    let minute = match *first {
        "noon" => 12 * 60,
        "midnight" => 0,
        word => {
            let (digits, half) = match (word.strip_suffix("am"), word.strip_suffix("pm")) {
                (Some(d), _) => (d, Some(0)),
                (_, Some(d)) => (d, Some(12)),
                _ => (word, None),
            };
            let (hour, minute) = digits.split_once(':').unwrap_or((digits, "0"));
            let (mut hour, minute): (i64, i64) = (hour.parse().ok()?, minute.parse().ok()?);
            match half {
                Some(half) if (1..=12).contains(&hour) => hour = hour % 12 + half,
                None if (0..24).contains(&hour) && digits.contains(':') => {}
                _ => return None,
            }
            if !(0..60).contains(&minute) {
                return None;
            }
            hour * 60 + minute
        }
    };
    let mut offset = None;
    if let Some(utc) = rest.first().and_then(|w| w.strip_prefix("utc")) {
        let sign = match utc.chars().next()? {
            '+' => 1,
            '-' => -1,
            _ => return None,
        };
        let (h, m) = utc[1..].split_once(':').unwrap_or((&utc[1..], "0"));
        let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
        if !(0..=14).contains(&h) || !(0..60).contains(&m) {
            return None;
        }
        offset = Some(sign * (h * 60 + m));
        rest = &rest[1..];
    }
    Some((Time { minute, offset }, rest))
}

/// The window a time is picked from, in UTC minutes of the day it is written for: it may start
/// before 0 or end after [`DAY`].
fn window<'a>(words: &'a [&'a str], zoned: bool) -> Result<((i64, i64), &'a [&'a str]), String> {
    let bad = || UNSUPPORTED.to_owned();
    let utc = |t: Time| match t.offset {
        Some(_) if zoned => Err("give a utc offset or a timezone, not both".to_owned()),
        offset => Ok(t.minute - offset.unwrap_or(0)),
    };
    Ok(match words {
        ["morning", rest @ ..] => ((6 * 60, 12 * 60), rest),
        ["early", "morning", rest @ ..] => ((6 * 60, 9 * 60), rest),
        ["late", "morning", rest @ ..] => ((9 * 60, 12 * 60), rest),
        ["around", rest @ ..] => {
            let (t, rest) = time(rest).ok_or_else(bad)?;
            let t = utc(t)?;
            ((t - 60, t + 60), rest)
        }
        ["between", rest @ ..] => {
            let (from, rest) = time(rest).ok_or_else(bad)?;
            let ["and", rest @ ..] = rest else {
                return Err(bad());
            };
            let (to, rest) = time(rest).ok_or_else(bad)?;
            let (from, mut to) = (utc(from)?, utc(to)?);
            if to <= from {
                to += DAY;
            }
            ((from, to), rest)
        }
        rest => ((0, DAY), rest),
    })
}

/// `monday`, `mon`: 0 is Sunday.
fn weekday(word: &str) -> Option<i64> {
    let word = word.trim_end_matches(',');
    (0..)
        .zip(DAY_NAMES)
        .find(|(_, name)| *name == word || &name[..3] == word)
        .map(|(n, _)| n)
}

/// The days field of `days`, moved by `shift` days.
fn days_field(days: &[i64], shift: i64) -> String {
    let mut days: Vec<i64> = days.iter().map(|d| (d + shift).rem_euclid(7)).collect();
    days.sort_unstable();
    days.dedup();
    if days == [1, 2, 3, 4, 5] {
        return "1-5".into();
    }
    let days: Vec<String> = days.iter().map(ToString::to_string).collect();
    days.join(",")
}

fn cron(words: &[&str], random: u64, zoned: bool) -> Result<String, String> {
    let bad = || UNSUPPORTED.to_owned();
    let (words, weekdays) = match words {
        [head @ .., "on", "weekdays"] => (head, true),
        _ => (words, false),
    };
    let workdays = [1, 2, 3, 4, 5];
    // A scattered minute of an interval and the days field of one.
    let pick = |n: u64| (random % n) as i64;
    let any_day = if weekdays { "1-5" } else { "*" };
    // `minute hour` of a time picked in `window`, and the days it moves by in UTC.
    let at = |(from, to): (i64, i64)| {
        let t = from + pick(u64::try_from(to - from).unwrap_or(1).max(1));
        let clock = t.rem_euclid(DAY);
        (format!("{} {}", clock % 60, clock / 60), t.div_euclid(DAY))
    };
    let daily = |rest: &[&str]| {
        let (window, rest) = window(rest, zoned)?;
        if !rest.is_empty() {
            return Err(bad());
        }
        let (clock, shift) = at(window);
        let days = match weekdays {
            true => days_field(&workdays, shift),
            false => "*".into(),
        };
        Ok(format!("{clock} * * {days}"))
    };
    match words {
        ["daily", rest @ ..] => daily(rest),
        ["hourly"] => Ok(format!("{} * * * {any_day}", pick(60))),
        ["weekly", rest @ ..] if !weekdays => {
            let mut days = Vec::new();
            let mut rest = rest;
            if let ["on", tail @ ..] = rest {
                rest = tail;
                while let Some((word, tail)) = rest.split_first() {
                    match weekday(word) {
                        Some(day) => days.push(day),
                        None if *word == "and" && !days.is_empty() => {}
                        None => break,
                    }
                    rest = tail;
                }
                if days.is_empty() {
                    return Err(bad());
                }
            } else {
                days.push(pick(7));
            }
            let (window, rest) = window(rest, zoned)?;
            if !rest.is_empty() {
                return Err(bad());
            }
            let (clock, shift) = at(window);
            Ok(format!("{clock} * * {}", days_field(&days, shift)))
        }
        ["bi-weekly"] if !weekdays => Ok(format!("{} */14 * *", at((0, DAY)).0)),
        ["tri-weekly"] if !weekdays => Ok(format!("{} */21 * *", at((0, DAY)).0)),
        ["every", rest @ ..] => {
            let (n, unit, long) = match rest {
                [n, unit] => (n.parse::<i64>().map_err(|_| bad())?, *unit, true),
                [short] => {
                    let digits = short.find(|c: char| !c.is_ascii_digit()).ok_or_else(bad)?;
                    let n = short[..digits].parse().map_err(|_| bad())?;
                    (n, &short[digits..], false)
                }
                _ => return Err(bad()),
            };
            let unit = match (unit, long) {
                ("minutes", true) | ("m", false) => 'm',
                ("hours" | "hour", true) | ("h", false) => 'h',
                ("days" | "day", true) | ("d", false) => 'd',
                ("w", false) => 'w',
                ("mo", false) => 'M',
                _ => return Err(bad()),
            };
            match unit {
                'm' if (5..=60).contains(&n) && 60 % n == 0 => Ok(match n {
                    60 => format!("{} * * * {any_day}", pick(60)),
                    n => format!("{}-59/{n} * * * {any_day}", pick(n as u64)),
                }),
                'h' if (1..=24).contains(&n) && 24 % n == 0 => Ok(match n {
                    1 => format!("{} * * * {any_day}", pick(60)),
                    24 => daily(&[])?,
                    n => format!("{} */{n} * * {any_day}", pick(60)),
                }),
                'd' if n == 1 => daily(&[]),
                'd' if (2..=31).contains(&n) && !weekdays => {
                    Ok(format!("{} */{n} * *", at((0, DAY)).0))
                }
                'w' if n == 1 && !weekdays => Ok(format!("{} * * {}", at((0, DAY)).0, pick(7))),
                'w' if (2..=4).contains(&n) && !weekdays => {
                    Ok(format!("{} */{} * *", at((0, DAY)).0, 7 * n))
                }
                'M' if (1..=12).contains(&n) && !weekdays => {
                    let months = match n {
                        1 => "*".into(),
                        n => format!("*/{n}"),
                    };
                    Ok(format!("{} {} {months} *", at((0, DAY)).0, 1 + pick(28)))
                }
                _ => Err("the interval is not supported".into()),
            }
        }
        _ => Err(bad()),
    }
}

#[cfg(test)]
#[path = "gh_aw_schedule_tests.rs"]
mod tests;
