//! `agent.prompt` (#1988): the server types a prompt for the agent of a terminal, with the checks
//! of `prompt_agent` (ADR 0012) and those of a phone (ADR 0037, "What a phone may call"): no
//! control characters and no text the harness reads as a shell command or a slash command, so a
//! prompt is never terminal input or settings by another name. Waiting for the agent to start is
//! the client's concern; the request answers once the text is written.

use poimen_protocol::{AgentPrompt, AgentPromptResult, PromptRefusal};

use super::*;

/// `agent.prompt`: refuses bad text with `invalid_params` and an agent that takes no prompt with
/// `{sent: false, refused}`, both without writing; otherwise writes `text` and CR.
pub(super) fn agent_prompt(shared: &Shared, p: AgentPrompt) -> ApiResult {
    check_text(&p.text).map_err(|why| (ErrorCode::InvalidParams, why.to_string()))?;
    let data = format!("{}\r", p.text);
    let mut inner = lock(&shared.inner);
    let entry = terminal_mut(&mut inner, &p.terminal_id)?;
    if let Some(refused) = refusal(entry).or_else(|| draft(entry)) {
        return Ok(json!(AgentPromptResult {
            sent: false,
            refused: Some(refused),
        }));
    }
    type_prompt(shared, inner, &p.terminal_id, &data)?;
    Ok(json!(AgentPromptResult {
        sent: true,
        refused: None,
    }))
}

/// Writes `data` (a prompt and CR) to the terminal and counts it as input. The caller has checked
/// the readiness under `inner`, which is released before the write: it may block on a full PTY.
pub(crate) fn type_prompt(
    shared: &Shared,
    mut inner: MutexGuard<'_, Inner>,
    terminal_id: &str,
    data: &str,
) -> Result<(), (ErrorCode, String)> {
    let entry = terminal_mut(&mut inner, terminal_id)?;
    let writer = input::running_host(entry, terminal_id)?.writer();
    entry.last_input_ms = Some(now_millis());
    entry.last_typed_ms = entry.last_input_ms;
    reset_error_on_input(shared, &mut inner, terminal_id, data);
    drop(inner);
    writer
        .write(data.as_bytes())
        .map_err(|e| (ErrorCode::Internal, e))
}

/// Why the terminal's agent takes no prompt now. A hibernated agent has exited (or is exiting):
/// the text would reach the shell.
pub(crate) fn refusal(entry: &TerminalEntry) -> Option<PromptRefusal> {
    if entry.info.hibernated.is_some() {
        return Some(PromptRefusal::NoAgent);
    }
    match entry.info.agent.as_ref().map(|a| a.status) {
        None | Some(AgentStatus::Gone) => Some(PromptRefusal::NoAgent),
        Some(AgentStatus::Working) => Some(PromptRefusal::Working),
        Some(AgentStatus::Blocked) => Some(PromptRefusal::Blocked),
        Some(AgentStatus::Idle | AgentStatus::Done | AgentStatus::Error) => None,
    }
}

/// The terminal's input box holds unsent text: the prompt and CR would be appended to it and
/// submit it, and a draft that starts with `!` or `/` would make the prompt a command.
pub(crate) fn draft(entry: &TerminalEntry) -> Option<PromptRefusal> {
    let since = entry
        .info
        .agent
        .as_ref()
        .and_then(|a| a.status_since)
        .unwrap_or(0);
    unsent_input(entry, since).then_some(PromptRefusal::Draft)
}

/// Whether the terminal may hold unsent input for its agent: a client's draft, or any input
/// after `since` (the agent's last status change), also in its millisecond, which may be after it. Any input, not only typed text: a key like
/// up-arrow recalls history into the input box. Also the hibernation's test, whose exit input
/// would land in it.
pub(crate) fn unsent_input(entry: &TerminalEntry, since: u64) -> bool {
    entry.stream.has_draft() || entry.last_input_ms.is_some_and(|input| input >= since)
}

/// Why `text` is no prompt: empty or only whitespace, a control character (ESC, CR, LF, tab, DEL,
/// C1) would act as keys, an invisible format character (Unicode category Cf: zero-width, bidi
/// controls, U+FEFF) can hide a command from a reader or from a harness that trims it, and a
/// leading `!` (shell mode) or `/` (a command) after whitespace is not a prompt.
pub(crate) fn check_text(text: &str) -> Result<(), &'static str> {
    if text.trim().is_empty() {
        return Err("the prompt must not be empty");
    }
    if text.chars().any(char::is_control) {
        return Err("the prompt must not contain control characters");
    }
    if text.chars().any(is_format) {
        return Err("the prompt must not contain invisible format characters");
    }
    if text.trim_start().starts_with(['!', '/']) {
        return Err("the prompt must not start with `!` or `/`");
    }
    Ok(())
}

/// Whether `c` is of Unicode category Cf (format), as of Unicode 15.1.
pub(crate) fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::check_text;

    #[test]
    fn empty_or_whitespace_only_text_is_refused() {
        for text in ["", " ", "\u{a0}\u{3000}"] {
            assert!(check_text(text).is_err(), "{text:?} must be refused");
        }
    }

    #[test]
    fn invisible_format_characters_are_refused() {
        for text in [
            "\u{feff}/clear",
            "a\u{200b}b",
            "a\u{200f}b",
            "a\u{202e}b",
            "a\u{2066}b",
            "a\u{e0041}",
        ] {
            assert!(check_text(text).is_err(), "{text:?} must be refused");
        }
    }

    #[test]
    fn control_characters_are_refused() {
        for text in [
            "a\x1b[A", "a\rb", "a\nb", "a\tb", "a\x7f", "a\u{9b}", "\x03",
        ] {
            assert!(check_text(text).is_err(), "{text:?} must be refused");
        }
    }

    #[test]
    fn a_leading_bang_or_slash_is_refused_after_whitespace_too() {
        for text in ["!rm -rf ~", "/model opus", "  /clear", "\u{a0}!ls"] {
            assert!(check_text(text).is_err(), "{text:?} must be refused");
        }
    }

    #[test]
    fn plain_text_with_a_bang_or_slash_inside_is_a_prompt() {
        for text in ["fix the bug in src/a.rs!", "héllo, wörld 🙂"] {
            assert_eq!(check_text(text), Ok(()), "{text:?}");
        }
    }
}
