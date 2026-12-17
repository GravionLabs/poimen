//! Claude Code's dialogs as 2.1.350 drew them in a 110-column PTY (#2060), fed to the server's
//! emulator; `RULE` and `DASH` stand for the full-width `─` and `╌` rows.

use poimen_protocol::{AgentQuestion, QuestionKind, ReportedQuestion};

use super::dialog_shows;
use crate::emulator::Emulator;

const COLS: u16 = 110;

/// Whether the screen of `rows` shows the dialog of `question`.
fn shows(rows: &[&str], question: &AgentQuestion) -> bool {
    let mut emulator = Emulator::new(COLS, 40, 100);
    let text = rows
        .iter()
        .map(|row| match *row {
            "RULE" => "─".repeat(usize::from(COLS)),
            "DASH" => "╌".repeat(usize::from(COLS)),
            row => row.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\r\n");
    emulator.feed(text.as_bytes());
    let (rows, cols) = emulator.screen_text();
    dialog_shows(&rows, cols, question)
}

fn permission(text: &str) -> AgentQuestion {
    AgentQuestion {
        id: "q1".into(),
        asked: ReportedQuestion {
            kind: QuestionKind::Permission,
            text: text.into(),
            choices: vec!["allow once".into(), "deny".into()],
        },
        asked_at: 1,
    }
}

fn question(text: &str, choices: &[&str]) -> AgentQuestion {
    AgentQuestion {
        id: "q1".into(),
        asked: ReportedQuestion {
            kind: QuestionKind::Question,
            text: text.into(),
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        },
        asked_at: 1,
    }
}

/// The first of two queued `Bash` dialogs.
const BASH: &[&str] = &[
    "❯ Run these two Bash commands as two parallel tool calls",
    "  Initialize git repo alpha-one-111",
    "  ⎿  $ git init -q alpha-one-111",
    "RULE",
    " Bash command",
    " Initialize git repo alpha-one-111",
    "DASH",
    " git init -q alpha-one-111",
    "DASH",
    " Do you want to proceed?",
    " ❯ 1. Yes",
    "   2. Yes, and don’t ask again for: git init *",
    "   3. Yes, and switch to auto mode · auto mode handles these prompts for you",
    "   4. No",
    " tab to amend · ctrl+x r to report unwanted prompt · esc to cancel",
];

#[test]
fn a_permission_is_shown_only_by_its_own_call_whole() {
    assert!(shows(BASH, &permission("Bash: git init -q alpha-one-111")));
    // The report of the dialog on screen was lost: the open question names the queued one.
    assert!(!shows(BASH, &permission("Bash: git init -q beta-two-222")));
    assert!(!shows(BASH, &permission("Bash: git init -q alpha-one")));
    assert!(!shows(
        BASH,
        &permission("Bash: git init -q alpha-one-111 /")
    ));
    assert!(!shows(BASH, &permission("Read: git init -q alpha-one-111")));
    // The description is no call.
    assert!(!shows(
        BASH,
        &permission("Bash: Initialize git repo alpha-one-111")
    ));
    assert!(!shows(BASH, &question("Pick a color?", &["Yes", "No"])));
}

/// An `AskUserQuestion` dialog, with a queued `Bash` call drawn above it.
const ASK: &[&str] = &[
    "  Echo long string and write it to out.txt",
    "  ⎿  $ echo hello | tee out.txt",
    "RULE",
    "  Ask · Color",
    "  Pick a color?",
    "  ❯ 1. Red",
    "       Red",
    "    2. Green",
    "       Green",
    "    3. Blue",
    "       Blue",
    "    4. Type something else",
    "  ↑/↓ to navigate · enter to select · esc to cancel",
];

#[test]
fn a_question_is_shown_by_its_text_and_its_menu_in_order() {
    assert!(shows(
        ASK,
        &question("Pick a color?", &["Red", "Green", "Blue"])
    ));
    assert!(!shows(
        ASK,
        &question("Pick a color?", &["Red", "Blue", "Green"])
    ));
    assert!(!shows(
        ASK,
        &question("Pick a colour?", &["Red", "Green", "Blue"])
    ));
    assert!(!shows(ASK, &question("Pick a color?", &["Red", "Green"])));
    // The queued call is drawn above the dialog, but it is not the dialog on screen.
    assert!(!shows(ASK, &permission("Bash: echo hello | tee out.txt")));
}

#[test]
fn a_long_call_is_shown_across_hard_wrapped_rows_only() {
    let long = [
        "RULE",
        " Bash command",
        " Echo long string and write it to out.txt",
        "DASH",
        " │ echo the-quick-brown-fox-jumps-over-the-lazy-dog-and-keeps-running-far-beyond-the-edge-of-this-terminal-wi",
        " │ ndow-xyz | tee out.txt",
        "DASH",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   4. No",
    ];
    let call = "echo the-quick-brown-fox-jumps-over-the-lazy-dog-and-keeps-running-far-beyond-the-edge-of-this-terminal-window-xyz | tee out.txt";
    assert!(shows(&long, &permission(&format!("Bash: {call}"))));
    let first_row = "echo the-quick-brown-fox-jumps-over-the-lazy-dog-and-keeps-running-far-beyond-the-edge-of-this-terminal-wi";
    assert!(!shows(&long, &permission(&format!("Bash: {first_row}"))));
    // A row that ends before the edge broke at a space the screen does not show: either call
    // would draw these rows, so neither is taken.
    let broken = [
        "RULE",
        " Bash command",
        "DASH",
        " │ rm -rf ~",
        " │ /build",
        "DASH",
        " ❯ 1. Yes",
    ];
    assert!(!shows(&broken, &permission("Bash: rm -rf ~/build")));
    assert!(!shows(&broken, &permission("Bash: rm -rf ~ /build")));
}

#[test]
fn read_and_web_search_are_shown_as_their_call() {
    let read = [
        "RULE",
        " Read file                                                                                             1 of 2",
        "DASH",
        " Read(/etc/hostname)",
        "DASH",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. Yes, allow reading from /etc during this session",
        "   3. No",
    ];
    assert!(shows(&read, &permission("Read: /etc/hostname")));
    assert!(!shows(&read, &permission("Read: /etc/host")));
    let search = [
        "RULE",
        " Tool use                                                                                              2 of 2",
        " │ Claude wants to search the web for: alacritty terminal",
        "DASH",
        " Web Search(\"alacritty terminal\")",
        "DASH",
        " │ This tool: Web Search",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   3. No",
    ];
    assert!(shows(&search, &permission("WebSearch: alacritty terminal")));
    assert!(!shows(&search, &permission("WebSearch: alacritty")));
}

#[test]
fn a_dialog_without_the_focus_or_no_dialog_shows_nothing() {
    // A subagent's dialog above the prompt box: a key goes into the box, not the dialog.
    let behind_prompt = [
        "RULE",
        " Fetch · from the web-fetch agent",
        " Claude wants to fetch content from example.com",
        "DASH",
        " url: https://example.com/",
        " prompt: What is the page title? Reply with the title only.",
        "DASH",
        " Do you want to allow Claude to fetch this content?",
        "   1. Yes",
        "   3. No, and tell Claude what to do differently",
        "RULE",
        "❯ ",
        "RULE",
        "  ⏸ manual mode on",
    ];
    assert!(!shows(
        &behind_prompt,
        &permission("WebFetch: https://example.com/")
    ));
    // The same dialog with the focus.
    let focused = &behind_prompt[..10];
    let focused: Vec<&str> = focused
        .iter()
        .map(|r| if *r == "   1. Yes" { " ❯ 1. Yes" } else { r })
        .collect();
    assert!(shows(
        &focused,
        &permission("WebFetch: https://example.com/")
    ));

    let idle = [
        "  Ran 2 shell commands",
        "RULE",
        "❯ 1. Red",
        "RULE",
        "  ⏸ manual mode on",
    ];
    assert!(!shows(&idle, &question("Pick a color?", &["Red", "Green"])));
    assert!(!shows(&[], &permission("Bash: ls")));
}
