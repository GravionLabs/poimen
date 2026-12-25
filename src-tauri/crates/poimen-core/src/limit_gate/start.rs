//! Which account a start is gated on. Claude, Copilot and Codex have the account of the start; opencode
//! (#1847) has the provider of its model, the account of an API-key budget.

use std::path::Path;

use poimen_protocol::{DEFAULT_ACCOUNT, OPENCODE_AGENT};

use super::gated_agent;

/// The harness and account a start of `argv` (program first) is gated on, with the chosen
/// `account`; `None` for a start that is not gated: another program, or opencode without a model.
pub fn start_account<S: AsRef<str>>(
    argv: &[S],
    account: Option<&str>,
) -> Option<(&'static str, String)> {
    let (program, args) = argv.split_first()?;
    if let Some(agent) = gated_agent(program.as_ref()) {
        return Some((agent, account.unwrap_or(DEFAULT_ACCOUNT).to_owned()));
    }
    let stem = Path::new(program.as_ref()).file_stem()?.to_str()?;
    if !stem.eq_ignore_ascii_case(OPENCODE_AGENT) {
        return None;
    }
    Some((OPENCODE_AGENT, provider(args)?))
}

/// The part before `/` of the model opencode's arguments name; the last one wins.
fn provider<S: AsRef<str>>(args: &[S]) -> Option<String> {
    let mut args = args.iter().map(AsRef::as_ref);
    let mut model = None;
    while let Some(arg) = args.next() {
        match arg {
            "--" => break,
            // Its value is text, also when it looks like an option.
            "--prompt" => {
                args.next();
            }
            "--model" | "-m" => model = args.next(),
            _ => {
                let joined = arg
                    .strip_prefix("--model=")
                    .or_else(|| arg.strip_prefix("-m="));
                model = joined.or(model);
            }
        }
    }
    let (provider, _) = model?.split_once('/')?;
    (!provider.is_empty()).then(|| provider.to_owned())
}

/// The words of the first command of a shell line: quotes group and are dropped, an unquoted
/// `;`, `|`, `&` or line break ends it. Nothing is expanded.
pub fn command_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in line.trim_start().chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None, ';' | '|' | '&' | '\n') => break,
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (_, c) => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use poimen_protocol::{AccountLimits, LimitReading};

    use super::super::{StartGate, Thresholds, signal, start_gate, windows_at};
    use super::*;

    fn account_of(argv: &[&str]) -> Option<(&'static str, String)> {
        start_account(argv, None)
    }

    #[test]
    fn opencode_is_gated_on_the_provider_of_its_model() {
        let on = |p: &str| Some(("opencode", p.to_owned()));
        for argv in [
            &["opencode", "--model", "anthropic/claude"][..],
            &["/opt/bin/opencode", "-m", "anthropic/claude"],
            &["opencode.cmd", "--model=anthropic/claude"],
            &["opencode", "run", "-m=anthropic/claude", "--", "go"],
            &[
                "opencode",
                "-m",
                "openai/gpt",
                "--model",
                "anthropic/claude",
            ],
        ] {
            assert_eq!(account_of(argv), on("anthropic"), "{argv:?}");
        }
        assert_eq!(
            account_of(&["opencode", "-m", "openrouter/meta/llama"]),
            on("openrouter")
        );
    }

    #[test]
    fn opencode_without_a_model_with_a_provider_is_not_gated() {
        for argv in [
            &["opencode"][..],
            &["opencode", "--session", "ses_1"],
            &["opencode", "--model"],
            &["opencode", "--model", "claude"],
            &["opencode", "--model", "/claude"],
            &["opencode", "--prompt", "--model=a/b"],
            &["opencode", "run", "--", "--model=a/b"],
        ] {
            assert_eq!(account_of(argv), None, "{argv:?}");
        }
    }

    #[test]
    fn claude_copilot_and_codex_keep_the_account_of_the_start() {
        assert_eq!(
            start_account(&["claude", "--model", "a/b"], Some("work")),
            Some(("claude", "work".to_owned()))
        );
        assert_eq!(
            account_of(&["copilot"]),
            Some(("copilot", "default".to_owned()))
        );
        assert_eq!(
            account_of(&["codex", "-m", "a/b"]),
            Some(("codex", "default".to_owned()))
        );
        assert_eq!(account_of(&["gemini"]), None);
        assert_eq!(account_of(&[]), None);
    }

    #[test]
    fn the_words_of_a_command_line_are_those_of_its_first_command() {
        assert_eq!(
            command_words(" opencode run --model=\"a/b\" 'use -m c/d; now' && claude"),
            ["opencode", "run", "--model=a/b", "use -m c/d; now"]
        );
        assert_eq!(
            command_words("'/my dir/claude' ''| x"),
            ["/my dir/claude", ""]
        );
        assert!(command_words("  ").is_empty());
    }

    /// 2026-12-06T08:00:00Z.
    const NOW: u64 = 1_796_544_000_000;

    fn budget(window: &str, share: f64) -> AccountLimits {
        AccountLimits {
            agent: "opencode".into(),
            account: "anthropic".into(),
            readings: vec![LimitReading {
                agent: "opencode".into(),
                account: "anthropic".into(),
                window: window.into(),
                utilization: Some(share),
                resets_at: Some("2027-01-01T00:00:00Z".into()),
                read_at: NOW,
            }],
            error: None,
        }
    }

    #[test]
    fn a_reached_window_of_codex_is_named_until_the_reading_is_old() {
        let mut a = budget("five_hour", 0.86);
        a.agent = "codex".into();
        a.account = "default".into();
        a.readings[0].agent = "codex".into();
        let gate = |now| start_gate(Some(&a), &Thresholds::default(), now, &TimeZone::UTC);
        assert_eq!(
            gate(NOW),
            StartGate::Refused("Codex 5h at 86 %, resets 2027-01-01 00:00".into())
        );
        assert!(matches!(
            gate(NOW + super::super::MAX_AGE_MS + 1),
            StartGate::Unknown(_)
        ));
    }

    #[test]
    fn a_budget_window_has_the_seven_day_thresholds() {
        let gate = |window, share| {
            let a = budget(window, share);
            start_gate(Some(&a), &Thresholds::default(), NOW, &TimeZone::UTC)
        };
        for (window, label) in [
            ("budget_day", "day budget"),
            ("budget_month", "month budget"),
        ] {
            assert_eq!(gate(window, 0.849), StartGate::Open);
            assert_eq!(
                gate(window, 0.85),
                StartGate::Refused(format!(
                    "opencode anthropic {label} at 85 %, resets 2027-01-01 00:00"
                ))
            );
            let hard = signal(&serde_json::Value::Null, &mut Vec::new()).thresholds;
            let at = |share| windows_at(Some(&budget(window, share)), &hard, NOW).len();
            assert_eq!((at(0.989), at(0.99), at(1.4)), (0, 1, 1));
        }
    }
}
