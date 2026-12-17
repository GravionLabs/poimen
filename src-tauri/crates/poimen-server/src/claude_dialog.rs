//! Whether the dialog on Claude Code's screen is the one a question was made for (#2060).
//!
//! Hooks of queued dialogs run at once, and a report that never arrives (the hook gave up after
//! its time budget, or the server was busy) is invisible: the open question may name another
//! dialog than the one on screen. So `agent.answer` reads the screen before it types a key: the
//! focused dialog must show the question's text and choices, or the call a permission request
//! names. Everything is matched whole (a row, or the rows of one hard-wrapped call), never as a
//! part of a longer text, so a call that only starts like the question's is not taken for it. A
//! layout this does not know shows nothing, which refuses the answer.
//!
//! The layout is Claude Code 2.1.350's, read from its screen in a PTY: a full-width `─` rule above
//! the dialog, the focused menu's first entry `❯ 1. …`, and for a permission request the call
//! between two `╌` rules, hard-wrapped behind `│ ` when it is wider than the screen. A dialog of
//! a subagent sits above the prompt box, which keeps the focus: no entry carries `❯` then.

use poimen_protocol::{AgentQuestion, QuestionKind};

use crate::emulator::ScreenRow;

/// A tool whose permission request a device may answer: the one input field that says what the
/// call does, and how the dialog shows it (`before` the field, `after` it, and what may follow
/// the row besides the closing rule).
pub(crate) struct Answerable {
    pub tool: &'static str,
    pub field: &'static str,
    before: &'static str,
    after: &'static str,
    then: Option<&'static str>,
}

/// The tools whose permission dialog poimen can recognize on screen. `Glob` and `Grep` are not
/// among them: their dialog was never seen, so it could not be told from another one.
const ANSWERABLE: [Answerable; 4] = [
    Answerable {
        tool: "Bash",
        field: "command",
        before: "",
        after: "",
        then: None,
    },
    Answerable {
        tool: "Read",
        field: "file_path",
        before: "Read(",
        after: ")",
        then: None,
    },
    Answerable {
        tool: "WebSearch",
        field: "query",
        before: "Web Search(\"",
        after: "\")",
        then: None,
    },
    Answerable {
        tool: "WebFetch",
        field: "url",
        before: "url: ",
        after: "",
        then: Some("prompt: "),
    },
];

/// The answerable tool named `tool`.
pub(crate) fn answerable(tool: &str) -> Option<&'static Answerable> {
    ANSWERABLE.iter().find(|a| a.tool == tool)
}

/// Whether `rows` (the visible screen, `cols` wide) show the focused dialog of `question`.
pub(crate) fn dialog_shows(rows: &[ScreenRow], cols: usize, question: &AgentQuestion) -> bool {
    // The focused menu: its first entry carries the pointer, and no rule follows (a prompt box
    // below would have the focus).
    let Some(menu) = rows
        .iter()
        .rposition(|r| r.text.trim_start().starts_with("❯ 1. "))
    else {
        return false;
    };
    if rows[menu..].iter().any(|r| rule(r, '─')) {
        return false;
    }
    let Some(top) = rows[..menu].iter().rposition(|r| rule(r, '─')) else {
        return false;
    };
    let head = &rows[top + 1..menu];
    let entries: Vec<(&str, &str)> = rows[menu..].iter().filter_map(entry).collect();
    let asked = &question.asked;
    match asked.kind {
        QuestionKind::Question => {
            // The menu adds at most one entry of its own ("Type something else").
            let n = asked.choices.len();
            let menu_fits = (n..=n + 1).contains(&entries.len())
                && entries.iter().zip(1..).zip(&asked.choices).all(
                    |(((number, label), k), choice)| *number == k.to_string() && label == choice,
                );
            menu_fits && shows_text(head, &asked.text)
        }
        QuestionKind::Permission => {
            entries.first() == Some(&("1", "Yes")) && shows_call(head, cols, &asked.text)
        }
    }
}

/// Whether the row is a rule of `c` only.
fn rule(row: &ScreenRow, c: char) -> bool {
    let t = row.text.trim();
    !t.is_empty() && t.chars().all(|x| x == c)
}

/// The number and label of a menu entry (`2. Green`, `❯ 1. Yes`).
fn entry(row: &ScreenRow) -> Option<(&str, &str)> {
    let t = row.text.trim_start();
    let t = t.strip_prefix("❯ ").unwrap_or(t);
    let (number, label) = t.split_once(". ")?;
    let digits = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    digits.then_some((number, label))
}

/// Whether the text of a question is one row of the dialog, or several word-wrapped ones.
fn shows_text(head: &[ScreenRow], text: &str) -> bool {
    (0..head.len()).any(|start| {
        let mut joined = String::new();
        head[start..].iter().any(|row| {
            if !joined.is_empty() {
                joined.push(' ');
            }
            joined.push_str(row.text.trim());
            joined == text
        })
    })
}

/// Whether the call of a permission question (`Tool: field`) is the first thing between the `╌`
/// rules of the dialog, whole: one row, or rows behind `│ ` that each reach the right edge but
/// the last (a hard wrap, so no space was lost at a break).
fn shows_call(head: &[ScreenRow], cols: usize, text: &str) -> bool {
    let Some((tool, value)) = text.split_once(": ") else {
        return false;
    };
    let Some(a) = answerable(tool) else {
        return false;
    };
    let call = format!("{}{value}{}", a.before, a.after);
    let ends = |row: Option<&ScreenRow>| {
        row.is_some_and(|r| {
            rule(r, '╌') || a.then.is_some_and(|p| r.text.trim_start().starts_with(p))
        })
    };
    (1..head.len())
        .filter(|&i| rule(&head[i - 1], '╌'))
        .any(|start| {
            let first = &head[start];
            if first.text.trim() == call && ends(head.get(start + 1)) {
                return true;
            }
            let mut joined = String::new();
            for (i, row) in head.iter().enumerate().skip(start) {
                let Some(part) = row.text.trim_start().strip_prefix("│ ") else {
                    return false;
                };
                joined.push_str(part);
                if joined == call && ends(head.get(i + 1)) {
                    return true;
                }
                if row.end < cols.saturating_sub(1) || joined.len() >= call.len() {
                    return false;
                }
            }
            false
        })
}

#[cfg(test)]
#[path = "claude_dialog_tests.rs"]
mod tests;
