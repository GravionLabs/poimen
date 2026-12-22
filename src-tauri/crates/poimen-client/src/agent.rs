//! Starting an agent in a terminal and sending it a prompt (#156). The server runs no agent
//! logic: it types into the PTY and learns the agent's state from its hook reports
//! (`terminal.report_agent`), so both calls here are typed input plus a wait on the terminal's
//! `agent` field.

mod answer;
mod grant;
mod question;
mod session;
mod watch;
mod worktree_rule;

use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};

use poimen_protocol::{AgentInfo, AgentStatus, Terminal, TerminalSetDraft, TerminalStatus};

pub use session::{
    Authorized, CONFIRM_WAIT, RUN_ENV, SessionContext, SessionEnd, SessionError, SessionEvent,
    SessionRequest, WriteAsk, WriteError, authorize_write, authorize_write_as,
    authorize_write_with, confirm_refusal, harnesses_of, run_session,
};
pub use watch::{CANCEL_TICK, Watched, watch_agent, watch_agent_until, watch_exit_until};

use crate::{AttachmentWriter, Client, ClientError, to_value};

/// How long `start_agent` waits for the `SessionStart` report of the agent.
pub const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How long `prompt_agent` waits for the agent to react to a submitted prompt.
pub const PROMPT_WAIT: Duration = Duration::from_secs(10);

const POLL: Duration = Duration::from_millis(50);

/// The pause between a prompt and its Enter. Claude Code takes a fast burst of input as a paste
/// and keeps an Enter that arrives with it as part of the paste, so the prompt stayed unsent in
/// its input box (#2041). How long it collects a paste cannot be observed, hence a fixed pause.
const SUBMIT_GAP: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub enum AgentError {
    Client(ClientError),
    /// The terminal does not exist.
    NotFound(String),
    /// The terminal already has an agent, so nothing was typed.
    AlreadyRunning,
    /// The terminal's process ended before the agent reported.
    Exited,
    /// The terminal runs cmd.exe, whose quoting cannot carry arbitrary arguments.
    UnsupportedShell,
    /// No `SessionStart` report within the time.
    Timeout(Duration),
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AgentError::Client(e) => write!(f, "{e}"),
            AgentError::NotFound(id) => write!(f, "terminal {id} not found"),
            AgentError::AlreadyRunning => write!(f, "the terminal already has an agent"),
            AgentError::Exited => write!(f, "the terminal ended before the agent started"),
            AgentError::UnsupportedShell => write!(
                f,
                "cannot start an agent in cmd.exe: it cannot quote arguments safely; \
                 install PowerShell (pwsh) so terminals use it"
            ),
            AgentError::Timeout(limit) => write!(
                f,
                "the agent did not report within {} s; are the poimen hooks installed \
                 (`poimen integration install claude|copilot`)?",
                limit.as_secs()
            ),
        }
    }
}

impl std::error::Error for AgentError {}

impl From<ClientError> for AgentError {
    fn from(e: ClientError) -> Self {
        AgentError::Client(e)
    }
}

/// What happened to a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptResult {
    /// Submitted; the agent then reported this status (`Working` or `Blocked`).
    Started(AgentStatus),
    /// Submitted, but the agent reported no activity in time.
    Stalled,
    /// Nothing was sent: the agent is blocked at a dialog.
    Blocked,
    /// Nothing was sent: the agent is working.
    Working,
    /// Nothing was sent: no agent reported in this terminal.
    NoAgent,
}

/// The kind of shell a terminal runs, which decides how words are quoted for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    /// sh, bash, zsh, fish and the like: single quotes, an apostrophe as `'\''`.
    Posix,
    /// pwsh and powershell: single quotes, an apostrophe doubled.
    PowerShell,
    /// cmd.exe: no usable quoting, so no command line is built.
    Cmd,
}

impl ShellKind {
    /// The kind of the program at `path` (either path separator, `.exe` ignored, any case). Any
    /// program that is not PowerShell or cmd is taken as POSIX.
    pub fn of(path: &str) -> Self {
        let name = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "pwsh" | "powershell" => ShellKind::PowerShell,
            "cmd" => ShellKind::Cmd,
            _ => ShellKind::Posix,
        }
    }
}

/// The command line that starts `program` with `args` in a shell of `kind`: every word
/// single-quoted when it holds anything but plain characters, so a prompt with spaces stays one
/// argument. PowerShell takes a leading quoted word as a string, not as a command, so a quoted
/// program gets the call operator `&`. Empty arguments are dropped. `None` for cmd.exe, which has
/// no such quoting.
pub fn command_line(program: &str, args: &[String], kind: ShellKind) -> Option<String> {
    if kind == ShellKind::Cmd {
        return None;
    }
    let line = std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| quote(w, kind))
        .collect::<Vec<_>>()
        .join(" ");
    Some(if kind == ShellKind::PowerShell && line.starts_with('\'') {
        format!("& {line}")
    } else {
        line
    })
}

/// Like [`command_line`], with `env` set for that command only (an account's directory, #1351):
/// POSIX shells take `NAME='value' program ...`; PowerShell sets `$env:NAME` before and removes it
/// after the program, so later commands of the shell do not inherit it. `None` for cmd.exe or a
/// name that is not a plain variable name. Values are always single-quoted.
pub fn command_line_with_env(
    env: &BTreeMap<String, String>,
    program: &str,
    args: &[String],
    kind: ShellKind,
) -> Option<String> {
    command_line_under(env, "", program, args, kind)
}

/// [`command_line_with_env`] with `under` in front of the program: the `sandbox-run` line of a
/// profile ([`poimen_core::sandbox_profile::line_prefix`], ADR 0044), empty for none. `None`
/// also for a shell that cannot run it, so nothing starts unsandboxed instead.
pub fn command_line_under(
    env: &BTreeMap<String, String>,
    under: &str,
    program: &str,
    args: &[String],
    kind: ShellKind,
) -> Option<String> {
    if !under.is_empty() && kind != ShellKind::Posix {
        return None;
    }
    let line = format!("{under}{}", command_line(program, args, kind)?);
    if env.is_empty() {
        return Some(line);
    }
    if !env.keys().all(|k| poimen_core::harness::is_env_name(k)) {
        return None;
    }
    Some(match kind {
        ShellKind::PowerShell => {
            let set: Vec<String> = env
                .iter()
                .map(|(k, v)| format!("$env:{k}='{}'", v.replace('\'', "''")))
                .collect();
            let unset: Vec<String> = env.keys().map(|k| format!("Remove-Item Env:{k}")).collect();
            format!("{}; {line}; {}", set.join("; "), unset.join("; "))
        }
        _ => {
            let set: Vec<String> = env
                .iter()
                .map(|(k, v)| format!("{k}='{}'", v.replace('\'', r"'\''")))
                .collect();
            format!("{} {line}", set.join(" "))
        }
    })
}

/// Whether `program` is a built-in harness without hooks: it never reports, so
/// [`Client::start_agent`] would only time out; use [`Client::start_unreported`]. Any other
/// program without hooks of its own (a user's wrapper script) may report and is waited for.
/// Every built-in harness has hooks since opencode got its plugin (#1382), so none matches now;
/// the check stays for the next built-in one without.
pub fn never_reports(program: &str) -> bool {
    let name = std::path::Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(program);
    !poimen_protocol::HOOK_KINDS.contains(&name)
        && poimen_core::harness::default_harnesses()
            .iter()
            .any(|h| h.command.first().is_some_and(|c| c == name))
}

fn quote(word: &str, kind: ShellKind) -> String {
    // PowerShell reads `,` as the array operator, a leading `@` as splatting and a bare `%` as
    // ForEach-Object, so its bare set is narrower than POSIX's.
    let plain = |c: char| {
        c.is_ascii_alphanumeric()
            || match kind {
                ShellKind::PowerShell => r"_+=:./\-".contains(c),
                _ => "_@%+=:,./-".contains(c),
            }
    };
    // PowerShell splits a bare `-v1.0` into `-v1` and `.0`.
    let split = kind == ShellKind::PowerShell && word.starts_with('-') && word.contains('.');
    if word.chars().all(plain) && !split {
        word.to_owned()
    } else if kind == ShellKind::PowerShell {
        // PowerShell also ends a string at a typographic single quote.
        let quotes = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];
        let doubled = |c: char| std::iter::repeat_n(c, if quotes.contains(&c) { 2 } else { 1 });
        format!("'{}'", word.chars().flat_map(doubled).collect::<String>())
    } else {
        // fish reads `\'` and `\\` inside single quotes, so a backslash goes outside them too.
        let mut quoted = String::with_capacity(word.len() + 2);
        for c in word.chars() {
            match c {
                '\'' | '\\' => quoted.extend(["'\\", c.encode_utf8(&mut [0; 4]), "'"]),
                _ => quoted.push(c),
            }
        }
        format!("'{quoted}'")
    }
}

impl Client {
    /// Sets the account the harness `agent` starts with in the terminal, or clears it
    /// (`terminal.set_account`, #1351); answers the environment the start sets. An older server
    /// answers `unknown_method`.
    pub fn set_account(
        &self,
        terminal_id: &str,
        agent: &str,
        account: Option<&str>,
    ) -> Result<BTreeMap<String, String>, ClientError> {
        let params = poimen_protocol::account::TerminalSetAccount {
            terminal_id: terminal_id.into(),
            agent: agent.into(),
            account: account.map(str::to_owned),
        };
        let answer = self.request("terminal.set_account", to_value(&params))?;
        serde_json::from_value::<poimen_protocol::account::AccountEnv>(answer)
            .map(|a| a.env)
            .map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// Asks whether the agent in a terminal is held at its limit (`limits.hold`, #1511), waiting at
    /// most `timeout`. An older server answers `unknown_method`.
    pub fn limits_hold(
        &self,
        params: &poimen_protocol::LimitsHold,
        timeout: Duration,
    ) -> Result<poimen_protocol::LimitsHoldAnswer, ClientError> {
        let answer = self.request_within("limits.hold", to_value(params), timeout)?;
        serde_json::from_value(answer).map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// The limit readings of the server's accounts (`limits.get`, #1509). An older server answers
    /// `unknown_method`.
    pub fn limits(&self) -> Result<poimen_protocol::LimitsSnapshot, ClientError> {
        let answer = self.request("limits.get", serde_json::json!({}))?;
        serde_json::from_value(answer).map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// Lets the held agent in a terminal continue (`limits.release`, #1512).
    pub fn limits_release(&self, terminal_id: &str) -> Result<(), ClientError> {
        let params = poimen_protocol::LimitsRelease {
            terminal_id: terminal_id.into(),
        };
        self.request("limits.release", to_value(&params)).map(drop)
    }

    /// Acknowledges the status of the agent in a terminal (`terminal.mark_seen`, #1369).
    pub fn mark_seen(&self, terminal_id: &str) -> Result<(), crate::ClientError> {
        let params = poimen_protocol::status::TerminalMarkSeen {
            terminal_id: terminal_id.into(),
        };
        let params = serde_json::to_value(params).unwrap_or_default();
        self.request("terminal.mark_seen", params).map(drop)
    }

    fn find_terminal(&self, terminal_id: &str) -> Result<Terminal, AgentError> {
        self.list_terminals(None)?
            .into_iter()
            .find(|t| t.id == terminal_id)
            .ok_or_else(|| AgentError::NotFound(terminal_id.to_owned()))
    }

    /// Runs `program args` in the terminal (which sits at a shell prompt) and returns once the
    /// agent's `SessionStart` report arrives, or fails after `timeout`. A terminal that already
    /// has an agent is refused before anything is typed.
    pub fn start_agent(
        &self,
        terminal_id: &str,
        program: &str,
        args: &[String],
        timeout: Duration,
    ) -> Result<AgentInfo, AgentError> {
        self.start_agent_in(terminal_id, &BTreeMap::new(), program, args, timeout)
    }

    /// [`Client::start_agent`] with `env` set for the agent only (the answer of
    /// [`Client::set_account`]).
    pub fn start_agent_in(
        &self,
        terminal_id: &str,
        env: &BTreeMap<String, String>,
        program: &str,
        args: &[String],
        timeout: Duration,
    ) -> Result<AgentInfo, AgentError> {
        self.start_agent_under(terminal_id, env, "", program, args, timeout)
    }

    /// [`Client::start_agent_in`] with the agent under a sandbox ([`command_line_under`]).
    pub fn start_agent_under(
        &self,
        terminal_id: &str,
        env: &BTreeMap<String, String>,
        under: &str,
        program: &str,
        args: &[String],
        timeout: Duration,
    ) -> Result<AgentInfo, AgentError> {
        let terminal = self.find_terminal(terminal_id)?;
        if terminal.agent.is_some() {
            return Err(AgentError::AlreadyRunning);
        }
        let kind = terminal
            .program
            .as_deref()
            .map_or(ShellKind::Posix, ShellKind::of);
        let line = command_line_under(env, under, program, args, kind)
            .ok_or(AgentError::UnsupportedShell)?;
        self.input(terminal_id, &format!("{line}\r"))?;
        let deadline = Instant::now() + timeout;
        loop {
            let terminal = self.find_terminal(terminal_id)?;
            if let Some(agent) = terminal.agent {
                return Ok(agent);
            }
            if terminal.status == TerminalStatus::Exited {
                return Err(AgentError::Exited);
            }
            if Instant::now() >= deadline {
                return Err(AgentError::Timeout(timeout));
            }
            std::thread::sleep(POLL);
        }
    }

    /// Runs `program args` for an agent without hooks, which never reports: returns right after
    /// the command line is typed, without waiting. The terminal then shows no agent status. A
    /// terminal that already has an agent is refused before anything is typed.
    pub fn start_unreported(
        &self,
        terminal_id: &str,
        program: &str,
        args: &[String],
    ) -> Result<(), AgentError> {
        self.start_unreported_in(terminal_id, &BTreeMap::new(), program, args)
    }

    /// [`Client::start_unreported`] with `env` set for the agent only.
    pub fn start_unreported_in(
        &self,
        terminal_id: &str,
        env: &BTreeMap<String, String>,
        program: &str,
        args: &[String],
    ) -> Result<(), AgentError> {
        self.start_unreported_under(terminal_id, env, "", program, args)
    }

    /// [`Client::start_unreported_in`] with the agent under a sandbox ([`command_line_under`]).
    pub fn start_unreported_under(
        &self,
        terminal_id: &str,
        env: &BTreeMap<String, String>,
        under: &str,
        program: &str,
        args: &[String],
    ) -> Result<(), AgentError> {
        let terminal = self.find_terminal(terminal_id)?;
        if terminal.agent.is_some() {
            return Err(AgentError::AlreadyRunning);
        }
        let kind = terminal
            .program
            .as_deref()
            .map_or(ShellKind::Posix, ShellKind::of);
        let line = command_line_under(env, under, program, args, kind)
            .ok_or(AgentError::UnsupportedShell)?;
        self.input(terminal_id, &format!("{line}\r"))?;
        Ok(())
    }

    /// Types `text` and Enter into a terminal that runs an agent without hooks (started with
    /// `start_unreported`): no status is read, none is waited for. The caller knows the terminal
    /// runs such an agent; the server cannot tell it from a plain shell.
    pub fn prompt_unreported(&self, terminal_id: &str, text: &str) -> Result<(), AgentError> {
        self.find_terminal(terminal_id)?;
        self.input(terminal_id, &format!("{text}\r"))?;
        Ok(())
    }

    /// Types `text` and Enter into the terminal of the agent, unless the agent is working or
    /// blocked, then waits up to `wait` for it to report `Working` or `Blocked`.
    pub fn prompt_agent(
        &self,
        terminal_id: &str,
        text: &str,
        wait: Duration,
    ) -> Result<PromptResult, AgentError> {
        self.prompt_agent_with(terminal_id, wait, || Ok(text.to_owned()))
    }

    /// [`Client::prompt_agent`] with a text that is made only when it is going to be typed: a
    /// refused prompt never calls `text`.
    pub fn prompt_agent_with(
        &self,
        terminal_id: &str,
        wait: Duration,
        text: impl FnOnce() -> Result<String, ClientError>,
    ) -> Result<PromptResult, AgentError> {
        match self.find_terminal(terminal_id)?.agent.map(|a| a.status) {
            None | Some(AgentStatus::Gone) => return Ok(PromptResult::NoAgent),
            Some(AgentStatus::Working) => return Ok(PromptResult::Working),
            Some(AgentStatus::Blocked) => return Ok(PromptResult::Blocked),
            Some(AgentStatus::Idle | AgentStatus::Done | AgentStatus::Error) => {}
        }
        // The text and its Enter are two writes, SUBMIT_GAP apart; the wait starts with the Enter.
        self.input(terminal_id, &text()?)?;
        let submit_at = Instant::now() + SUBMIT_GAP;
        let mut deadline = None;
        loop {
            if deadline.is_none() && Instant::now() >= submit_at {
                self.input(terminal_id, "\r")?;
                deadline = Some(Instant::now() + wait);
            }
            if let Some(deadline) = deadline {
                match self.find_terminal(terminal_id)?.agent.map(|a| a.status) {
                    Some(status @ (AgentStatus::Working | AgentStatus::Blocked)) => {
                        return Ok(PromptResult::Started(status));
                    }
                    _ if Instant::now() >= deadline => return Ok(PromptResult::Stalled),
                    _ => {}
                }
            }
            std::thread::sleep(POLL);
        }
    }
}

impl AttachmentWriter {
    /// Tells the server that this client holds an unsent prompt draft for the terminal (or no
    /// longer does); the server does not hibernate the terminal's agent meanwhile. The draft ends
    /// with the attachment.
    pub fn set_draft(&mut self, draft: bool) -> Result<(), ClientError> {
        let params = to_value(&TerminalSetDraft {
            terminal_id: self.terminal_id.clone(),
            draft,
        });
        self.send("terminal.set_draft", params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn line(kind: ShellKind, args: &[&str]) -> Option<String> {
        command_line("claude", &words(args), kind)
    }

    #[test]
    fn an_account_env_is_set_for_the_agent_only_and_quoted() {
        let env = BTreeMap::from([("CLAUDE_CONFIG_DIR".to_owned(), "/h/it's dir".to_owned())]);
        let args = words(&["--resume", "s 1"]);
        assert_eq!(
            command_line_with_env(&env, "claude", &args, ShellKind::Posix).unwrap(),
            r"CLAUDE_CONFIG_DIR='/h/it'\''s dir' claude --resume 's 1'"
        );
        assert_eq!(
            command_line_with_env(&env, "claude", &args, ShellKind::PowerShell).unwrap(),
            "$env:CLAUDE_CONFIG_DIR='/h/it''s dir'; claude --resume 's 1'; Remove-Item Env:CLAUDE_CONFIG_DIR"
        );
        assert_eq!(
            command_line_with_env(&env, "claude", &args, ShellKind::Cmd),
            None
        );
        assert_eq!(
            command_line_with_env(&BTreeMap::new(), "claude", &args, ShellKind::Posix),
            command_line("claude", &args, ShellKind::Posix)
        );
        let bad = BTreeMap::from([("A=1;x".to_owned(), "v".to_owned())]);
        assert_eq!(
            command_line_with_env(&bad, "claude", &args, ShellKind::Posix),
            None
        );
    }

    #[test]
    fn every_built_in_harness_reports_so_none_is_started_unreported() {
        // opencode reports through its plugin since #1382, so it is waited for like Claude Code.
        for program in ["opencode", "/usr/local/bin/opencode", "opencode.exe"] {
            assert!(!never_reports(program), "{program}");
        }
        for program in ["claude", "/opt/copilot", "gemini", "sleep", "my-wrapper"] {
            assert!(!never_reports(program), "{program}");
        }
        for harness in poimen_core::harness::default_harnesses() {
            assert!(!never_reports(&harness.command[0]), "{}", harness.id);
        }
    }

    #[test]
    fn plain_words_stay_bare_in_every_quoting_shell() {
        for kind in [ShellKind::Posix, ShellKind::PowerShell] {
            assert_eq!(
                line(kind, &["--model", "opus-4.5"]).unwrap(),
                "claude --model opus-4.5"
            );
        }
    }

    #[test]
    fn posix_quotes_an_apostrophe_with_the_escape_sequence() {
        assert_eq!(
            line(ShellKind::Posix, &["fix it's \"bug\" $(x)\nnow"]).unwrap(),
            "claude 'fix it'\\''s \"bug\" $(x)\nnow'"
        );
        assert_eq!(
            line(ShellKind::Posix, &["don't stop"]).unwrap(),
            "claude 'don'\\''t stop'"
        );
    }

    /// fish takes `\'` inside single quotes as an apostrophe, so the text after it would run.
    #[test]
    fn posix_keeps_a_backslash_outside_the_quotes() {
        assert_eq!(
            line(ShellKind::Posix, &[r"a\'; ls"]).unwrap(),
            r"claude 'a'\\''\''; ls'"
        );
    }

    #[test]
    fn powershell_doubles_a_typographic_quote() {
        assert_eq!(
            line(ShellKind::PowerShell, &["Bob\u{2019}; ls"]).unwrap(),
            "claude 'Bob\u{2019}\u{2019}; ls'"
        );
    }

    #[test]
    fn powershell_doubles_an_apostrophe() {
        assert_eq!(
            line(ShellKind::PowerShell, &["don't stop"]).unwrap(),
            "claude 'don''t stop'"
        );
        assert_eq!(
            line(ShellKind::PowerShell, &["two words", "$x"]).unwrap(),
            "claude 'two words' '$x'"
        );
    }

    #[test]
    fn powershell_quotes_comma_at_and_percent() {
        assert_eq!(
            line(ShellKind::PowerShell, &["a,b", "@x", "%", r"C:\tmp\f.txt"]).unwrap(),
            r"claude 'a,b' '@x' '%' C:\tmp\f.txt"
        );
        assert_eq!(
            line(ShellKind::Posix, &["a,b", "@x", "%"]).unwrap(),
            "claude a,b @x %"
        );
    }

    #[test]
    fn powershell_calls_a_quoted_program() {
        let program = r"C:\Program Files\x\loop.exe";
        let args = words(&["M016"]);
        assert_eq!(
            command_line(program, &args, ShellKind::PowerShell).unwrap(),
            r"& 'C:\Program Files\x\loop.exe' M016"
        );
        let env = BTreeMap::from([("A".to_owned(), "v".to_owned())]);
        assert_eq!(
            command_line_with_env(&env, program, &args, ShellKind::PowerShell).unwrap(),
            r"$env:A='v'; & 'C:\Program Files\x\loop.exe' M016; Remove-Item Env:A"
        );
        assert_eq!(
            command_line("/opt/my tools/loop", &args, ShellKind::Posix).unwrap(),
            "'/opt/my tools/loop' M016"
        );
    }

    #[test]
    fn powershell_quotes_a_dash_word_with_a_dot() {
        assert_eq!(
            line(ShellKind::PowerShell, &["-v1.0", "-v1"]).unwrap(),
            "claude '-v1.0' -v1"
        );
        assert_eq!(line(ShellKind::Posix, &["-v1.0"]).unwrap(), "claude -v1.0");
    }

    #[test]
    fn empty_arguments_are_dropped() {
        for kind in [ShellKind::Posix, ShellKind::PowerShell] {
            assert_eq!(
                command_line(" codex ", &words(&["", "  "]), kind).unwrap(),
                "codex"
            );
        }
    }

    #[test]
    fn cmd_gets_no_command_line() {
        assert_eq!(line(ShellKind::Cmd, &["a b"]), None);
        assert_eq!(line(ShellKind::Cmd, &[]), None);
    }

    #[test]
    fn the_shell_kind_follows_the_program_name() {
        assert_eq!(ShellKind::of("/bin/zsh"), ShellKind::Posix);
        assert_eq!(
            ShellKind::of(r"C:\Program Files\PowerShell\7\pwsh.exe"),
            ShellKind::PowerShell
        );
        assert_eq!(ShellKind::of("POWERSHELL.EXE"), ShellKind::PowerShell);
        assert_eq!(
            ShellKind::of(r"C:\Windows\System32\cmd.exe"),
            ShellKind::Cmd
        );
    }
}
