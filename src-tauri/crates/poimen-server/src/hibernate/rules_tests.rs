use poimen_core::harness::{Harness, default_harnesses};
use poimen_protocol::status::StatusChange;
use poimen_protocol::{AgentInfo, AgentStatus, Hibernated};
use serde_json::json;

use super::{Hibernation, TerminalState, after_minutes, decide};

/// When the agent turned `done`.
const SINCE: u64 = 1_000_000;
/// 30 minutes after [`SINCE`].
const DUE: u64 = 2_800_000;

fn done(kind: &str) -> AgentInfo {
    AgentInfo {
        status: AgentStatus::Done,
        agent: Some(kind.into()),
        session_id: Some("s-1".into()),
        status_since: Some(SINCE),
        ..Default::default()
    }
}

/// A terminal that meets every rule.
fn idle(agent: &AgentInfo) -> TerminalState<'_> {
    TerminalState {
        hibernated: false,
        osc: false,
        sandboxed: false,
        controller: false,
        draft: false,
        last_input_ms: None,
        has_host: true,
        agent: Some(agent),
        status_history: &[],
    }
}

fn at(terminal: TerminalState<'_>, now_ms: u64) -> Option<Hibernation> {
    decide(terminal, now_ms, Some(30), &default_harnesses())
}

#[test]
fn an_idle_done_agent_is_hibernated_with_the_exit_input_of_its_harness() {
    let agent = done("claude");
    assert_eq!(
        at(idle(&agent), DUE),
        Some(Hibernation {
            hibernated: Hibernated {
                agent: "claude".into(),
                session_id: "s-1".into(),
                since: DUE,
            },
            exit_input: "/exit".into(),
        })
    );
}

#[test]
fn the_idle_time_is_reached_to_the_millisecond() {
    let agent = done("claude");
    assert_eq!(at(idle(&agent), DUE - 1), None);
    assert!(at(idle(&agent), DUE).is_some());
    // A clock behind the report is no idle time.
    assert_eq!(at(idle(&agent), SINCE - 1), None);
}

#[test]
fn an_idle_time_too_large_for_milliseconds_is_never_reached() {
    let agent = done("claude");
    let decided = decide(
        idle(&agent),
        u64::MAX - 1,
        Some(u64::MAX),
        &default_harnesses(),
    );
    assert_eq!(decided, None);
}

#[test]
fn it_is_off_without_a_config_without_the_key_and_with_zero_or_an_invalid_value() {
    assert_eq!(after_minutes(None), None);
    for config in [
        json!({}),
        json!({"agents": {"hibernateAfter": 0}}),
        json!({"agents": {"hibernateAfter": "soon"}}),
    ] {
        assert_eq!(after_minutes(Some(&config)), None, "{config}");
    }
    let on = json!({"agents": {"hibernateAfter": 30}});
    assert_eq!(after_minutes(Some(&on)), Some(30));

    let agent = done("claude");
    let off = decide(idle(&agent), u64::MAX, None, &default_harnesses());
    assert_eq!(off, None);
}

#[test]
fn a_terminal_state_that_rules_it_out_is_left_alone() {
    let agent = done("claude");
    let ok = idle(&agent);
    for (reason, terminal) in [
        (
            "hibernated already",
            TerminalState {
                hibernated: true,
                ..ok
            },
        ),
        ("OSC 7501", TerminalState { osc: true, ..ok }),
        (
            "sandboxed",
            TerminalState {
                sandboxed: true,
                ..ok
            },
        ),
        (
            "a controller",
            TerminalState {
                controller: true,
                ..ok
            },
        ),
        ("a draft", TerminalState { draft: true, ..ok }),
        (
            "no host",
            TerminalState {
                has_host: false,
                ..ok
            },
        ),
        ("no agent", TerminalState { agent: None, ..ok }),
    ] {
        assert_eq!(at(terminal, DUE), None, "{reason}");
    }
}

#[test]
fn an_agent_that_is_not_done_is_never_hibernated() {
    for status in [
        AgentStatus::Working,
        AgentStatus::Blocked,
        AgentStatus::Gone,
    ] {
        let agent = AgentInfo {
            status,
            ..done("claude")
        };
        assert_eq!(at(idle(&agent), DUE), None, "{status:?}");
    }
}

#[test]
fn an_agent_without_kind_session_or_time_of_its_done_is_left_alone() {
    for (reason, agent) in [
        (
            "no kind",
            AgentInfo {
                agent: None,
                ..done("claude")
            },
        ),
        (
            "no session",
            AgentInfo {
                session_id: None,
                ..done("claude")
            },
        ),
        (
            "an empty session",
            AgentInfo {
                session_id: Some(String::new()),
                ..done("claude")
            },
        ),
        (
            "no time",
            AgentInfo {
                status_since: None,
                ..done("claude")
            },
        ),
    ] {
        assert_eq!(at(idle(&agent), DUE), None, "{reason}");
    }
}

#[test]
fn input_from_the_millisecond_of_done_on_blocks_it() {
    let agent = done("claude");
    let typed = |ms| TerminalState {
        last_input_ms: Some(ms),
        ..idle(&agent)
    };
    assert!(at(typed(SINCE - 1), DUE).is_some());
    assert_eq!(at(typed(SINCE), DUE), None);
    assert_eq!(at(typed(SINCE + 1), DUE), None);
}

#[test]
fn a_harness_that_cannot_end_or_resume_the_session_is_left_alone() {
    let claude = default_harnesses()
        .into_iter()
        .find(|h| h.id == "claude")
        .unwrap();
    let agent = done("claude");
    for (reason, harnesses) in [
        ("unknown", Vec::new()),
        (
            "no exit input",
            vec![Harness {
                exit_input: None,
                ..claude.clone()
            }],
        ),
        (
            "a blank exit input",
            vec![Harness {
                exit_input: Some("  ".into()),
                ..claude.clone()
            }],
        ),
        (
            "no resume arguments",
            vec![Harness {
                resume_args: Vec::new(),
                ..claude.clone()
            }],
        ),
    ] {
        let decided = decide(idle(&agent), DUE, Some(30), &harnesses);
        assert_eq!(decided, None, "{reason}");
    }
}

fn change(status: AgentStatus, source: &str) -> StatusChange {
    StatusChange {
        at: SINCE,
        status,
        source: Some(source.into()),
        message: None,
    }
}

#[test]
fn a_codex_is_hibernated_only_after_one_of_its_hooks_reported() {
    let agent = done("codex");
    let after = |history: &[StatusChange]| {
        let terminal = TerminalState {
            status_history: history,
            ..idle(&agent)
        };
        at(terminal, DUE)
    };
    let hooks = [
        change(AgentStatus::Working, "codex"),
        change(AgentStatus::Done, "codex"),
    ];
    assert!(after(&hooks).is_some());
    assert_eq!(after(&[change(AgentStatus::Done, "codex")]), None);
    // What another agent reported says nothing about the hooks of Codex.
    let other = [
        change(AgentStatus::Working, "claude"),
        change(AgentStatus::Done, "codex"),
    ];
    assert_eq!(after(&other), None);
}
