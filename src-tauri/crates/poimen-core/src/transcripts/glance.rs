//! The last words of a main transcript, for the cards of the agent board (#1370).

use super::{Block, parse_line};

/// The text of an assistant line of the main transcript: its text blocks joined, `None` for any
/// other line or one without text (a tool call alone).
pub fn assistant_text(line: &str) -> Option<String> {
    if !line.contains("\"assistant\"") || !line.contains("\"text\"") {
        return None;
    }
    text_of(line, "assistant")
}

/// The text of a prompt of the user: a `user` line with text blocks. A line that only carries
/// tool results has none, and a meta line is skipped by `parse_line`.
pub fn user_prompt(line: &str) -> Option<String> {
    if !line.contains("\"user\"") {
        return None;
    }
    text_of(line, "user").filter(|t| !t.trim_start().starts_with('<'))
}

fn text_of(line: &str, role: &str) -> Option<String> {
    let entry = parse_line(line)?.entry?;
    if entry.role != role {
        return None;
    }
    let text = entry
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_prompt_and_the_answer() {
        let prompt = r#"{"type":"user","message":{"role":"user","content":"Fix the build"}}"#;
        let answer = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Done."},{"type":"tool_use","id":"t","name":"Bash","input":{}}]}}"#;
        assert_eq!(user_prompt(prompt).as_deref(), Some("Fix the build"));
        assert_eq!(assistant_text(answer).as_deref(), Some("Done."));
        assert_eq!(user_prompt(answer), None);
        assert_eq!(assistant_text(prompt), None);
    }

    #[test]
    fn skips_tool_results_and_injected_markup() {
        let result = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"ok"}]}}"#;
        let markup = r#"{"type":"user","message":{"role":"user","content":"<command-name>/clear</command-name>"}}"#;
        assert_eq!(user_prompt(result), None);
        assert_eq!(user_prompt(markup), None);
    }
}
