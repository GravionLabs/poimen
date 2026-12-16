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
    // The write may block on a full PTY; do it outside the global lock.
    let writer = {
        let mut inner = lock(&shared.inner);
        let entry = terminal_mut(&mut inner, &p.terminal_id)?;
        if let Some(refused) = refusal(entry) {
            return Ok(json!(AgentPromptResult {
                sent: false,
                refused: Some(refused),
            }));
        }
        let writer = input::running_host(entry, &p.terminal_id)?.writer();
        entry.last_input_ms = Some(now_millis());
        entry.last_typed_ms = entry.last_input_ms;
        reset_error_on_input(shared, &mut inner, &p.terminal_id, &data);
        writer
    };
    writer
        .write(data.as_bytes())
        .map_err(|e| (ErrorCode::Internal, e))?;
    Ok(json!(AgentPromptResult {
        sent: true,
        refused: None,
    }))
}

/// Why the terminal's agent takes no prompt now. A hibernated agent has exited (or is exiting):
/// the text would reach the shell.
fn refusal(entry: &TerminalEntry) -> Option<PromptRefusal> {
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

/// Why `text` is no prompt: a control character (ESC, CR, LF, tab, DEL, C1) would act as keys,
/// and a leading `!` (shell mode) or `/` (a command) after whitespace is not a prompt.
fn check_text(text: &str) -> Result<(), &'static str> {
    if text.chars().any(char::is_control) {
        return Err("the prompt must not contain control characters");
    }
    if text.trim_start().starts_with(['!', '/']) {
        return Err("the prompt must not start with `!` or `/`");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_text;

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
        for text in ["fix the bug in src/a.rs!", "", "héllo, wörld 🙂"] {
            assert_eq!(check_text(text), Ok(()), "{text:?}");
        }
    }
}
