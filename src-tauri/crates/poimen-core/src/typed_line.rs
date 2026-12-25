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

/// Quotes `value` as one word for a line that is typed into a POSIX shell or fish: without the
/// characters that act as keys, and so that no shell ends the quotes early. fish reads `\'` and
/// `\\` between single quotes, so a backslash goes outside them. A line that reaches PowerShell all
/// the same gets several words, but never a command; [`Shell::quoted`] knows its quotes.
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

/// The shell a line is typed into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// sh, bash, zsh, fish and the like.
    Posix,
    PowerShell,
}

impl Shell {
    /// The one a new terminal of this machine runs.
    pub const fn local() -> Self {
        if cfg!(windows) {
            Self::PowerShell
        } else {
            Self::Posix
        }
    }

    /// `value` as one word, always in quotes.
    pub fn quoted(self, value: &str) -> String {
        match self {
            Self::Posix => quoted(value),
            Self::PowerShell => {
                let mut out = String::from("'");
                for c in without_keys(value).chars() {
                    // It also ends a string at a typographic single quote.
                    if matches!(c, '\'' | '\u{2018}'..='\u{201b}') {
                        out.push(c);
                    }
                    out.push(c);
                }
                out + "'"
            }
        }
    }

    /// `value` as one word, in quotes only when it needs them.
    pub fn word(self, value: &str) -> String {
        // PowerShell reads `,` as the array operator, a leading `@` as splatting and a bare `%`
        // as ForEach-Object, and splits a bare `-v1.0` into `-v1` and `.0`.
        let (others, split) = match self {
            Self::Posix => ("_@%+=:,./-", false),
            Self::PowerShell => (r"_+=:./\-", value.starts_with('-') && value.contains('.')),
        };
        let plain = |c: char| c.is_ascii_alphanumeric() || others.contains(c);
        if !value.is_empty() && value.chars().all(plain) && !split {
            value.to_owned()
        } else {
            self.quoted(value)
        }
    }

    /// The line that runs `argv`. PowerShell takes a leading quoted word as a string, not as a
    /// command, so there a quoted program gets the call operator `&`.
    pub fn line<S: AsRef<str>>(self, argv: &[S]) -> String {
        let words: Vec<String> = argv.iter().map(|a| self.word(a.as_ref())).collect();
        let line = words.join(" ");
        if self == Self::PowerShell && line.starts_with('\'') {
            format!("& {line}")
        } else {
            line
        }
    }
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

    #[test]
    fn powershell_gets_its_own_quotes() {
        let ps = Shell::PowerShell;
        assert_eq!(ps.word(r"C:\work"), r"C:\work");
        assert_eq!(ps.word(r"C:\work dir"), r"'C:\work dir'");
        assert_eq!(ps.quoted("it's \u{2019}\u{15}"), "'it''s \u{2019}\u{2019}'");
        assert_eq!(ps.word(""), "''");
        assert_eq!(
            ps.line(&[r"C:\my tools\a.exe", "a,b"]),
            r"& 'C:\my tools\a.exe' 'a,b'"
        );
        assert_eq!(Shell::Posix.line(&["a b", "a,b"]), "'a b' a,b");
    }

    #[test]
    fn powershell_reads_a_quoted_value_as_one_word() {
        let values = [
            r"C:\work dir\",
            "it's",
            "\u{2018}a\u{2019} \u{201b}; echo RAN #",
            "$(echo RAN) `echo RAN` \"",
        ];
        // PowerShell writes its caches and modules into its home directory.
        let home = tempfile::tempdir().unwrap();
        for shell in ["pwsh", "powershell"] {
            for value in values {
                let word = Shell::PowerShell.quoted(value);
                // Its code points, whatever the encoding of the output is.
                let line = format!(
                    "function f {{ $args.Count; ($args[0].ToCharArray() | % {{ [int]$_ }}) -join ' ' }}; f {word}"
                );
                let run = crate::test_env::command(shell, home.path())
                    .args(["-NoProfile", "-Command", &line])
                    .output();
                let Ok(out) = run else { continue };
                let points: Vec<String> = value.encode_utf16().map(|c| c.to_string()).collect();
                let text = String::from_utf8_lossy(&out.stdout);
                let lines: Vec<&str> = text.lines().map(str::trim).collect();
                assert_eq!(lines, ["1", &points.join(" ")], "{shell} {value}: {out:?}");
            }
        }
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
        let dir = tempfile::tempdir().unwrap();
        for (shell, args) in shells {
            let lines: Vec<String> = values
                .iter()
                .map(|v| format!("echo {}", quoted(v)))
                .collect();
            // A POSIX shell reads a file: Git Bash changes backslashes and quotes in its arguments.
            let posix = !shell.starts_with('p');
            let run = |script: &str| {
                let mut cmd = crate::test_env::command(shell, dir.path());
                if posix {
                    std::fs::write(dir.path().join("line"), script).unwrap();
                    cmd.args(&args[..args.len() - 1]).arg("line");
                } else {
                    cmd.args(args).arg(script);
                }
                cmd.current_dir(dir.path()).output()
            };
            // Not installed, or the `bash` of Windows without a WSL distribution.
            if !run("echo ok").is_ok_and(|out| out.stdout.trim_ascii() == b"ok") {
                continue;
            }
            let out = run(&lines.join("\n")).unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(text.contains("echo RAN"), "{shell}: {out:?}");
            assert!(text.lines().all(|l| l.trim() != "RAN"), "{shell}: {text}");
            if posix {
                let as_is: String = values.iter().map(|v| format!("{v}\n")).collect();
                assert_eq!(text, as_is, "{shell}");
            }
        }
    }
}
