//! Text that poimen types into a shell. A line editor takes control characters as keys, also between
//! quotes: `^U` drops what was typed before it, `^C` leaves the line, and the rest is a new command.

/// `text` without the characters that act as keys. A line break stays (between quotes the shell
/// reads on), as `\n` whatever it was; a tab becomes a space, since it would complete a word.
pub fn without_keys(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\r' | '\n' => Some('\n'),
            '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// What is typed to run `command`: [`without_keys`] and Enter.
pub fn typed(command: &str) -> String {
    without_keys(command) + "\r"
}

/// Quotes `value` as one word for a line that is typed: without the characters that act as keys, and
/// so that no shell ends the quotes early. fish reads `\'` and `\\` between single quotes, so a
/// backslash goes outside them. PowerShell ends them at a typographic single quote too and does not
/// know `'\''`, so such a character stands in double quotes; there the value becomes several words,
/// but never a command.
pub fn quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for c in without_keys(value).chars() {
        match c {
            '\'' | '\u{2018}'..='\u{201b}' => {
                out.push_str("'\"");
                out.push(c);
                out.push_str("\"'");
            }
            '\\' => out.push_str(r"'\\'"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_that_act_as_keys_are_left_out() {
        let all: String = (0..=0x9f).filter_map(char::from_u32).collect();
        let printable: String = (' '..='~').collect();
        assert_eq!(without_keys(&all), format!(" \n\n{printable}"));
        assert_eq!(without_keys("a\r\nb\rc\u{1b}[A \u{e4}"), "a\nb\nc[A \u{e4}");
        assert_eq!(typed("ls\u{15}\u{3}"), "ls\r");
    }

    #[test]
    fn quotes_and_backslashes_stand_outside_the_single_quotes() {
        assert_eq!(quoted("a b"), "'a b'");
        assert_eq!(quoted("it's"), r#"'it'"'"'s'"#);
        assert_eq!(quoted("it\u{2019}s"), "'it'\"\u{2019}\"'s'");
        assert_eq!(quoted(r"a\b"), r"'a'\\'b'");
        assert_eq!(quoted("a\u{15}b"), "'ab'");
    }

    /// Each shell that is installed runs a line with a hostile value as one command.
    #[test]
    fn no_shell_takes_a_command_out_of_a_quoted_value() {
        let values = [
            "x' ; echo RAN #",
            "x\\' ; echo RAN #",
            "x\u{2019} ; echo RAN #",
            "x\u{201b} ; echo RAN #",
            "x$(echo RAN) `echo RAN` \" ; echo RAN #",
        ];
        let shells: [(&str, &[&str]); 6] = [
            ("sh", &["-c"]),
            ("bash", &["--norc", "-c"]),
            ("zsh", &["-f", "-c"]),
            ("fish", &["--no-config", "-c"]),
            ("pwsh", &["-NoProfile", "-Command"]),
            ("powershell", &["-NoProfile", "-Command"]),
        ];
        for (shell, args) in shells {
            let lines: Vec<String> = values
                .iter()
                .map(|v| format!("echo {}", quoted(v)))
                .collect();
            let run = crate::gui_path::command(shell)
                .args(args)
                .arg(lines.join("\n"))
                .output();
            let Ok(out) = run else { continue };
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(text.contains("echo RAN"), "{shell}: {out:?}");
            assert!(text.lines().all(|l| l.trim() != "RAN"), "{shell}: {text}");
            if !shell.starts_with('p') {
                let as_is: String = values.iter().map(|v| format!("{v}\n")).collect();
                assert_eq!(text, as_is, "{shell}");
            }
        }
    }
}
