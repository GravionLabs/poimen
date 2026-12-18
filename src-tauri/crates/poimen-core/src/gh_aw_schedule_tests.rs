use super::*;
use crate::schedules::Timing;

/// The cron fields of the one trigger of `written`, which the scheduler must be able to read.
fn fields(written: &str) -> Vec<String> {
    let found = triggers(&json!({ "schedule": written }), "r/w.md");
    assert_eq!(found.len(), 1, "{written}");
    assert_eq!(found[0].get("error"), None, "{written}");
    let cron = found[0]["schedule"].as_str().unwrap();
    Timing::parse(cron, "UTC").unwrap_or_else(|e| panic!("{written}: {cron}: {e}"));
    cron.split(' ').map(str::to_owned).collect()
}

/// `minute hour` as minutes of the day.
fn minute_of_day(f: &[String]) -> i64 {
    f[1].parse::<i64>().unwrap() * 60 + f[0].parse::<i64>().unwrap()
}

#[test]
fn daily_and_its_windows_pick_a_time_inside_them() {
    assert_eq!(fields("daily")[2..], ["*", "*", "*"]);
    assert_eq!(fields("daily on weekdays")[4], "1-5");
    let within = |written: &str, from: i64, to: i64| {
        let at = minute_of_day(&fields(written));
        assert!((from..to).contains(&at), "{written}: {at}");
    };
    within("daily around 14:00", 13 * 60, 15 * 60);
    within("daily around 3pm", 14 * 60, 16 * 60);
    within("daily around noon", 11 * 60, 13 * 60);
    within("daily between 9:00 and 17:00", 9 * 60, 17 * 60);
    within("daily around 14:00 utc+9", 4 * 60, 6 * 60);
    within("daily around 9am utc-5", 13 * 60, 15 * 60);
    within("daily between 9am utc-5 and 5pm utc-5", 14 * 60, 22 * 60);
    let night = minute_of_day(&fields("daily between 22:00 and 02:00"));
    assert!(!(2 * 60..22 * 60).contains(&night), "{night}");
}

#[test]
fn weekly_names_its_days() {
    assert_eq!(fields("weekly")[2..4], ["*", "*"]);
    assert_eq!(fields("weekly on monday")[4], "1");
    assert_eq!(fields("weekly on tue and friday")[4], "2,5");
    let morning = fields("weekly on tuesday and wednesday morning");
    assert_eq!(morning[4], "2,3");
    assert!((6 * 60..12 * 60).contains(&minute_of_day(&morning)));
    let friday = fields("weekly on friday around 5pm");
    assert!((16 * 60..18 * 60).contains(&minute_of_day(&friday)));
    // Around midnight ahead of UTC, the day in UTC is the one before.
    assert_eq!(fields("weekly on monday around 02:00 utc+9")[4], "0");
}

#[test]
fn intervals_keep_their_cadence() {
    let minutes = fields("every 10 minutes");
    assert!(minutes[0].ends_with("-59/10"), "{minutes:?}");
    assert_eq!(fields("every 15m")[1], "*");
    assert_eq!(fields("hourly")[1], "*");
    assert_eq!(fields("hourly on weekdays")[4], "1-5");
    assert_eq!(fields("every 2 hours")[1], "*/2");
    assert_eq!(
        fields("every 6h on weekdays")[1..],
        ["*/6", "*", "*", "1-5"]
    );
    assert_eq!(fields("every 2 days")[2], "*/2");
    assert_eq!(fields("every 2w")[2], "*/14");
    assert_eq!(fields("bi-weekly")[2], "*/14");
    assert_eq!(fields("tri-weekly")[2], "*/21");
    assert_eq!(fields("every 2mo")[3], "*/2");
    assert_eq!(fields("every 1mo")[3], "*");
}

#[test]
fn a_fuzzy_time_is_stable_and_differs_between_workflows() {
    let of = |seed: &str| triggers(&json!("daily"), seed);
    assert_eq!(of("r/a.md"), of("r/a.md"));
    assert_ne!(of("r/a.md"), of("r/b.md"));
}

#[test]
fn what_is_not_a_known_schedule_says_why() {
    for written in [
        "every 2 weeks",
        "every 2 months",
        "every 90 minutes",
        "every 5h",
        "every 1m",
        "daily at 9",
        "daily around 25:00",
        "weekly on someday",
        "monthly",
    ] {
        let found = triggers(&json!({ "schedule": written }), "r/w.md");
        let error = found[0]["error"].as_str().unwrap_or_default();
        assert!(error.contains(written), "{written}: {found:?}");
    }
}

#[test]
fn the_shapes_of_on_give_one_trigger_each_and_events_none() {
    let count = |on: Value| triggers(&on, "r/w.md").len();
    assert_eq!(count(json!("daily")), 1);
    assert_eq!(count(json!("issues")), 0);
    assert_eq!(count(json!({"issues": {"types": ["opened"]}})), 0);
    assert_eq!(count(json!({"schedule": null})), 0);
    let found = triggers(
        &json!({"schedule": [
            {"cron": "0 9 * * 1"},
            {"cron": "daily around 9:00", "timezone": "Europe/Berlin"},
        ]}),
        "r/w.md",
    );
    assert_eq!(
        found[0],
        json!({"schedule": "0 9 * * 1", "timezone": "UTC"})
    );
    assert_eq!(found[1]["timezone"], "Europe/Berlin");
    assert_eq!(found[1].get("error"), None);
    let both = triggers(
        &json!({"schedule": [{"cron": "daily around 9:00 utc+1", "timezone": "UTC"}]}),
        "r/w.md",
    );
    assert!(both[0]["error"].is_string());
}

#[test]
fn the_seed_names_the_repository_and_the_file() {
    let file = Path::new("/home/u/app/.github/workflows/triage.md");
    assert_eq!(seed(file), "app/triage.md");
}
