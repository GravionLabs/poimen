//! Budgets per API-key provider (`limits.budgets` of the user config, #1809, ADR 0033): what may be
//! spent in a day or a month, and the calendar periods of local time they count in. Pure, except
//! for [`budgets_in`].

use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How long a budget lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Day,
    Month,
}

impl Period {
    /// The limit window of a budget of this period.
    pub fn window(self) -> &'static str {
        match self {
            Self::Day => "budget_day",
            Self::Month => "budget_month",
        }
    }

    /// The local calendar period `now_ms` (milliseconds since the epoch) is in.
    pub fn span(self, now_ms: u64) -> Option<Span> {
        self.span_in(now_ms, &TimeZone::system())
    }

    fn span_in(self, now_ms: u64, zone: &TimeZone) -> Option<Span> {
        let now = Timestamp::from_millisecond(i64::try_from(now_ms).ok()?).ok()?;
        let today = zone.to_datetime(now).date();
        let (format, last) = match self {
            Self::Day => ("%Y-%m-%d", today),
            Self::Month => ("%Y-%m", today.last_of_month()),
        };
        let midnight = last.tomorrow().ok()?.at(0, 0, 0, 0);
        let end = zone.to_timestamp(midnight).ok()?;
        Some(Span {
            key: today.strftime(format).to_string(),
            resets_at: end.to_string(),
        })
    }
}

/// One day or month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Its name: `2026-12-07` or `2026-12`.
    pub key: String,
    /// The next local midnight or first of the month (RFC 3339).
    pub resets_at: String,
}

/// An entry of `limits.budgets`.
#[derive(Debug, Clone, PartialEq)]
pub struct Budget {
    /// The provider id of opencode, such as `anthropic`.
    pub provider: String,
    /// US dollars, above 0.
    pub amount: f64,
    pub period: Period,
}

/// `limits.budgets` of the user config `root`. An invalid entry, and a second one of the same
/// provider and period, warns and is ignored. A `limits` that is no object is the warning of
/// [`crate::limit_gate::start_gate_thresholds`].
pub fn from_root(root: &Value, warnings: &mut Vec<String>) -> Vec<Budget> {
    let Some(value) = root.get("limits").and_then(|l| l.get("budgets")) else {
        return Vec::new();
    };
    let Some(entries) = value.as_array() else {
        warnings.push("limits.budgets must be a list".into());
        return Vec::new();
    };
    let mut out: Vec<Budget> = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        match parse(entry) {
            Ok(b)
                if out
                    .iter()
                    .any(|o| o.provider == b.provider && o.period == b.period) =>
            {
                warnings.push(format!(
                    "limits.budgets[{i}] repeats a budget of {}; ignored",
                    b.provider
                ));
            }
            Ok(budget) => out.push(budget),
            Err(why) => warnings.push(format!("limits.budgets[{i}] {why}; ignored")),
        }
    }
    out
}

fn parse(entry: &Value) -> Result<Budget, &'static str> {
    let provider = entry
        .get("provider")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .ok_or("needs a provider")?;
    let amount = entry
        .get("amount")
        .and_then(Value::as_f64)
        .filter(|a| a.is_finite() && *a > 0.0)
        .ok_or("needs an amount above 0")?;
    let period = match entry.get("period").and_then(Value::as_str) {
        Some("day") => Period::Day,
        Some("month") => Period::Month,
        _ => return Err("needs the period day or month"),
    };
    Ok(Budget {
        provider: provider.to_owned(),
        amount,
        period,
    })
}

/// The budgets of the config file below `home`, read now: none without a file, `None` for a file
/// that cannot be read (as while it is being edited).
pub fn budgets_in(home: &Path) -> Option<Vec<Budget>> {
    match std::fs::read_to_string(crate::settings::config_path(home)) {
        Ok(text) => {
            let root = crate::jsonc::from_str(&text).ok()?;
            Some(from_root(&root, &mut Vec::new()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ms(time: &str) -> u64 {
        time.parse::<Timestamp>()
            .unwrap()
            .as_millisecond()
            .try_into()
            .unwrap()
    }

    fn span(period: Period, time: &str, zone: &str) -> (String, String) {
        let span = period
            .span_in(ms(time), &TimeZone::get(zone).unwrap())
            .unwrap();
        (span.key, span.resets_at)
    }

    #[test]
    fn budgets_are_read_and_bad_or_repeated_entries_warn() {
        let root = json!({"limits": {"budgets": [
            {"provider": "anthropic", "amount": 50, "period": "month"},
            {"provider": "anthropic", "amount": 2.5, "period": "day"},
            {"provider": " openai ", "amount": 1, "period": "day"},
            {"provider": "anthropic", "amount": 9, "period": "month"},
            {"provider": "", "amount": 1, "period": "day"},
            {"provider": "x", "amount": 0, "period": "day"},
            {"provider": "x", "amount": "5", "period": "day"},
            {"provider": "x", "amount": 5, "period": "week"},
            "x",
        ]}});
        let mut warnings = Vec::new();
        let budgets = from_root(&root, &mut warnings);
        let read: Vec<_> = budgets
            .iter()
            .map(|b| (b.provider.as_str(), b.amount, b.period))
            .collect();
        assert_eq!(
            read,
            [
                ("anthropic", 50.0, Period::Month),
                ("anthropic", 2.5, Period::Day),
                ("openai", 1.0, Period::Day)
            ]
        );
        assert_eq!(
            warnings,
            [
                "limits.budgets[3] repeats a budget of anthropic; ignored",
                "limits.budgets[4] needs a provider; ignored",
                "limits.budgets[5] needs an amount above 0; ignored",
                "limits.budgets[6] needs an amount above 0; ignored",
                "limits.budgets[7] needs the period day or month; ignored",
                "limits.budgets[8] needs a provider; ignored",
            ]
        );
    }

    #[test]
    fn a_list_that_is_none_warns_with_the_other_limit_settings() {
        let mut warnings = Vec::new();
        crate::limit_gate::check_settings(&json!({"limits": {"budgets": {}}}), &mut warnings);
        assert_eq!(warnings, ["limits.budgets must be a list"]);
    }

    #[test]
    fn a_period_ends_at_local_midnight() {
        let berlin = "Europe/Berlin";
        // 00:30 on January 1 in Berlin.
        let late = "2026-12-31T23:30:00Z";
        let s = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            span(Period::Day, late, berlin),
            s("2027-01-01", "2027-01-01T23:00:00Z")
        );
        assert_eq!(
            span(Period::Month, late, berlin),
            s("2027-01", "2027-01-31T23:00:00Z")
        );
        assert_eq!(
            span(Period::Month, late, "UTC"),
            s("2026-12", "2027-01-01T00:00:00Z")
        );
        // The clocks change within the month.
        assert_eq!(
            span(Period::Month, "2026-03-10T12:00:00Z", berlin),
            s("2026-03", "2026-03-31T22:00:00Z")
        );
    }

    #[test]
    fn a_config_that_does_not_parse_is_not_one_without_budgets() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(budgets_in(home.path()), Some(Vec::new()));
        let path = crate::settings::config_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"limits": {"#).unwrap();
        assert_eq!(budgets_in(home.path()), None);
    }
}
