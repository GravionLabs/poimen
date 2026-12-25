//! The limit readings per harness account (ADR 0033, #1509): the server asks the usage endpoint of
//! Claude, and for the default Copilot login the quota of GitHub (#1514), for every account that is
//! in use and keeps the newest reading in memory (nothing in `server.json`). `limits.get` answers them, `limits.changed` tells a client to ask again.
//!
//! An account is in use while a terminal runs an agent of it, or while a client is connected (then
//! every account is). It is asked every 5 minutes; a 429 or a network error doubles the wait up
//! to 30 minutes, a success resets it. A failed request keeps the last reading.
//!
//! Codex is asked from nobody either: see [`codex`]. It is neither paused nor signaled.
//!
//! The budgets of opencode's providers (#1809) are asked from nobody: see [`spend`]. A running
//! opencode is on the provider of its last reported message (#1847); the start gate and the signal
//! act on it, the pause does not.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use poimen_core::limit_gate::{self, StartGate};
use poimen_core::usage::{self, Login, Window};
use poimen_core::{accounts, copilot_quota};
use poimen_protocol::{
    AccountLimits, AgentStatus, CLAUDE_AGENT, CODEX_AGENT, COPILOT_AGENT, DEFAULT_ACCOUNT,
    ErrorCode, Event, LimitReading, LimitsHold, LimitsHoldAnswer, LimitsRelease, LimitsSnapshot,
    OPENCODE_AGENT, Paused, Request, Terminal, TerminalReportAgent, TerminalStatus,
};

use crate::hibernate::config_root;
use crate::{ApiResult, Shared, lock, notify_declared, now_millis, parsed, terminal_mut};

mod codex;
mod report;
mod signal;
mod spend;

/// How often an account in use is asked.
pub(crate) const INTERVAL: Duration = Duration::from_secs(300);
/// The longest wait after failures.
pub(crate) const MAX_INTERVAL: Duration = Duration::from_secs(1800);
/// How often the poller looks which accounts are due.
const SWEEP: Duration = Duration::from_secs(5);
/// A pause mark goes when its hook has not asked for this long (it was killed); several of its
/// polls ([`crate::claude_hold::POLL`]).
const HOLD_EXPIRES: Duration = Duration::from_secs(100);

/// Reads the windows of an account's login of the harness `agent`; replaced by tests, so none goes
/// to the network.
pub trait LimitSource: Send + Sync {
    fn read(&self, agent: &str, login: &Login, home: &Path) -> Result<Vec<Window>, String>;
}

/// The usage endpoint with the account's credentials; for Copilot the quota of the `gh` login.
#[derive(Default)]
pub(crate) struct Endpoint {
    copilot_token: copilot_quota::TokenCache,
}

impl LimitSource for Endpoint {
    fn read(&self, agent: &str, login: &Login, home: &Path) -> Result<Vec<Window>, String> {
        if agent == COPILOT_AGENT {
            return copilot_quota::windows(
                &copilot_quota::System,
                &self.copilot_token,
                Instant::now(),
            );
        }
        usage::claude_windows(&usage::System {
            home: home.to_path_buf(),
            login: login.clone(),
        })
    }
}

/// The readings and the source they come from.
pub(crate) struct Limits {
    state: Mutex<State>,
    /// The held and the released terminals. Taken after `Shared::inner`.
    holds: Mutex<Holds>,
    /// The windows terminals were interrupted for (#1628). Taken after `Shared::inner`.
    interrupted: Mutex<signal::Interrupted>,
    spend: spend::Spend,
    /// The session files of Codex read so far. Taken before `Shared::inner`.
    codex: Mutex<codex::Files>,
    /// The provider of each terminal's opencode, by terminal id. Taken after `Shared::inner`.
    providers: Mutex<Providers>,
    started: Instant,
    pub(crate) source: RwLock<Arc<dyn LimitSource>>,
}

impl Limits {
    /// Reads the spend kept beside `state_file`.
    pub(crate) fn load(state_file: &Path) -> Self {
        Self {
            state: Mutex::default(),
            holds: Mutex::default(),
            interrupted: Mutex::default(),
            spend: spend::Spend::load(state_file),
            codex: Mutex::default(),
            providers: Mutex::default(),
            started: Instant::now(),
            source: RwLock::new(Arc::new(Endpoint::default())),
        }
    }
}

type Providers = HashMap<String, String>;

#[derive(Default)]
struct Holds {
    /// When a hook that holds last asked, by terminal id.
    asked: HashMap<String, Instant>,
    /// The pause the user ended early (`limits.release`), by terminal id.
    released: HashMap<String, Paused>,
}

#[derive(Default)]
struct Entry {
    readings: Vec<LimitReading>,
    error: Option<String>,
    /// The read time of the last success of the endpoint; a report older than it says nothing.
    endpoint_at: u64,
    interval: Duration,
    next: Option<Instant>,
}

/// An account: its harness and its name. Claude sorts first (see [`LimitsSnapshot`]).
type Account = (&'static str, String);

fn claude(account: &str) -> Account {
    (CLAUDE_AGENT, account.to_owned())
}

/// The readings and when each account is asked next.
#[derive(Default)]
pub(crate) struct State {
    accounts: BTreeMap<Account, Entry>,
}

impl State {
    /// Whether `account` is to be asked at `now`.
    fn due(&self, account: &Account, now: Instant) -> bool {
        self.accounts
            .get(account)
            .and_then(|e| e.next)
            .is_none_or(|next| next <= now)
    }

    /// Takes the result of a request read at `read_at` (milliseconds since the epoch); true when a
    /// reading or the error changed. A failure keeps the last reading. A window a report read
    /// after `read_at` stays.
    fn apply(
        &mut self,
        account: &Account,
        result: Result<Vec<Window>, String>,
        now: Instant,
        read_at: u64,
    ) -> bool {
        let entry = self.accounts.entry(account.clone()).or_default();
        let before = (entry.readings.clone(), entry.error.clone());
        match result {
            Ok(windows) => {
                let newer: Vec<LimitReading> = entry
                    .readings
                    .drain(..)
                    .filter(|r| r.read_at > read_at)
                    .collect();
                entry.readings = windows
                    .into_iter()
                    .map(|w| LimitReading {
                        agent: account.0.to_owned(),
                        account: account.1.clone(),
                        window: usage::window_key(&w.label).to_owned(),
                        utilization: w.used_percent.map(|p| p / 100.0),
                        resets_at: w.resets_at,
                        read_at,
                    })
                    .collect();
                report::merge(&mut entry.readings, newer);
                entry.endpoint_at = read_at;
                entry.error = None;
                entry.interval = INTERVAL;
            }
            Err(error) => {
                entry.interval = if usage::is_transient(&error) {
                    (entry.interval.max(INTERVAL) * 2).min(MAX_INTERVAL)
                } else {
                    INTERVAL
                };
                entry.error = Some(error);
            }
        }
        entry.next = Some(now + entry.interval);
        !same(&before.0, &entry.readings) || before.1 != entry.error
    }

    fn snapshot(&self) -> LimitsSnapshot {
        LimitsSnapshot {
            accounts: self
                .accounts
                .iter()
                .map(|((agent, account), e)| AccountLimits {
                    agent: (*agent).to_owned(),
                    account: account.clone(),
                    readings: e.readings.clone(),
                    error: e.error.clone(),
                })
                .collect(),
        }
    }
}

/// Whether two lists of readings say the same, whenever they were read.
fn same(a: &[LimitReading], b: &[LimitReading]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            (&x.window, x.utilization, &x.resets_at) == (&y.window, y.utilization, &y.resets_at)
        })
}

/// The logins of the accounts: the `claude` entries of the config and the default one, then the
/// default login of Copilot on a machine that has the Copilot CLI (`~/.copilot`, or a running
/// agent of it): without it `gh` is never asked for a token. A Claude config entry named `default`
/// is ignored: a terminal without an account runs on `~/.claude`.
fn logins(shared: &Shared, running: &[Account]) -> Vec<(Account, Login)> {
    let Some(home) = shared.home.as_deref() else {
        return Vec::new();
    };
    let root = config_root(shared).unwrap_or(serde_json::Value::Null);
    let mut out: Vec<(Account, Login)> = accounts::from_root(&root, &mut Vec::new())
        .iter()
        .filter(|a| a.agent == CLAUDE_AGENT && a.name != DEFAULT_ACCOUNT)
        .map(|a| (claude(&a.name), Login::Dir(accounts::dir_path(a, home))))
        .collect();
    out.push((claude(DEFAULT_ACCOUNT), Login::Default));
    let copilot = (COPILOT_AGENT, DEFAULT_ACCOUNT.to_owned());
    if home.join(".copilot").is_dir() || running.contains(&copilot) {
        out.push((copilot, Login::Default));
    }
    out
}

/// The account a running agent is on, for the pause and the signal: Claude's by name, `default` without one; opencode's is its
/// `provider`, unmapped without one. A named Copilot account is not mapped, and neither is another
/// harness.
fn account_of(agent: &str, account: Option<&str>, provider: Option<&str>) -> Option<Account> {
    match agent {
        CLAUDE_AGENT => Some(claude(account.unwrap_or(DEFAULT_ACCOUNT))),
        COPILOT_AGENT if account.is_none() => Some((COPILOT_AGENT, DEFAULT_ACCOUNT.to_owned())),
        OPENCODE_AGENT => Some((OPENCODE_AGENT, provider?.to_owned())),
        _ => None,
    }
}

/// The account of the agent that runs in a terminal.
fn running_account(info: &Terminal, providers: &Providers) -> Option<Account> {
    if info.status != TerminalStatus::Running || info.hibernated.is_some() {
        return None;
    }
    let agent = info.agent.as_ref()?;
    if agent.status == AgentStatus::Gone {
        return None;
    }
    let provider = providers.get(&info.id).map(String::as_str);
    account_of(agent.agent.as_deref()?, info.account.as_deref(), provider)
}

/// The accounts with a running agent.
fn running(shared: &Shared) -> Vec<Account> {
    let inner = lock(&shared.inner);
    let providers = lock(&shared.limits.providers);
    inner
        .terminals
        .iter()
        .filter_map(|t| running_account(&t.info, &providers))
        .collect()
}

impl Shared {
    /// The opencode of the terminal reported a message of `provider`.
    fn note_provider(&self, terminal_id: &str, provider: &str) {
        let inner = lock(&self.inner);
        let mut providers = lock(&self.limits.providers);
        providers.retain(|id, _| inner.terminals.iter().any(|t| t.info.id == *id));
        if inner.terminals.iter().any(|t| t.info.id == terminal_id) {
            providers.insert(terminal_id.to_owned(), provider.to_owned());
        }
    }

    /// The readings of all accounts read so far, then the budgets.
    fn readings(&self) -> LimitsSnapshot {
        let mut snapshot = lock(&self.limits.state).snapshot();
        snapshot.accounts.extend(self.spend_accounts());
        snapshot
    }

    /// The clock the readings of `agent` are dated by: the budgets and the windows of Codex follow
    /// the server's clock.
    fn reading_clock(&self, agent: &str) -> u64 {
        if agent == OPENCODE_AGENT || agent == CODEX_AGENT {
            self.clock_ms()
        } else {
            now_millis()
        }
    }
}

/// `terminal.report_agent`. opencode reports `idle` only when it starts and `gone` when it exits:
/// the provider of the one before is not the one of the next.
pub(crate) fn report_agent(shared: &Shared, p: TerminalReportAgent) -> ApiResult {
    let ends = matches!(p.status, AgentStatus::Idle | AgentStatus::Gone);
    if ends && p.agent.as_deref() == Some(OPENCODE_AGENT) {
        lock(&shared.limits.providers).remove(&p.terminal_id);
    }
    crate::agent_state::terminal_report_agent(shared, p)
}

/// Which of `logins` are in use: all with a client connected, else the ones with a running agent.
fn in_use(
    logins: Vec<(Account, Login)>,
    running: &[Account],
    clients: bool,
) -> Vec<(Account, Login)> {
    logins
        .into_iter()
        .filter(|(account, _)| clients || running.contains(account))
        .collect()
}

impl Shared {
    /// One look at the accounts: asks each one in use that is due, tells the subscribers when a
    /// reading or an error changed.
    pub(crate) fn limits_sweep(&self, now: Instant) {
        self.expire_holds(now);
        let Some(home) = self.home.clone() else {
            return;
        };
        self.spend_update(None);
        let clients = !lock(&self.subscribers).is_empty();
        let running = running(self);
        let logins = logins(self, &running);
        let wanted = in_use(logins.clone(), &running, clients);
        let source = Arc::clone(&self.limits.source.read().unwrap_or_else(|e| e.into_inner()));
        let mut changed = false;
        for (account, login) in wanted {
            if !lock(&self.limits.state).due(&account, now) {
                continue;
            }
            // The request runs without a lock: it can take its whole timeout. A report that
            // arrives meanwhile is newer than its answer.
            let read_at = now_millis();
            let result = source.read(account.0, &login, &home);
            changed |= lock(&self.limits.state).apply(&account, result, Instant::now(), read_at);
        }
        changed |= self.codex_sweep(&home);
        if changed {
            notify_declared(&mut lock(&self.subscribers), &Event::LimitsChanged {});
        }
        self.signal_sweep(now, logins, &home);
    }
}

impl Shared {
    /// The start gate (#1510) of an `agent` of `account`: `Err` with the reason at its threshold.
    /// Without a valid reading the start is allowed and logged; `what` names it in the log.
    pub(crate) fn start_gate(&self, agent: &str, account: &str, what: &str) -> Result<(), String> {
        let snapshot = self.readings();
        let found = snapshot.find(agent, account);
        let thresholds = limit_gate::thresholds_in(self.home.as_deref());
        let now = self.reading_clock(agent);
        match limit_gate::start_gate_at(found, &thresholds, now) {
            StartGate::Open => Ok(()),
            StartGate::Unknown(why) => {
                self.log("limits", &format!("start gate: {why}; {what} is allowed"));
                Ok(())
            }
            StartGate::Refused(reason) => Err(format!(
                "the account is at its limit for new agents: {reason}"
            )),
        }
    }
}

/// Whether a Claude agent with the `CLAUDE_CONFIG_DIR` `config_dir` is on `login`.
fn is_on(login: &Login, config_dir: Option<&str>, home: &Path) -> bool {
    let default = home.join(".claude");
    let expected = match login {
        Login::Dir(dir) => dir.as_path(),
        Login::Default => &default,
    };
    config_dir.map_or(default.as_path(), Path::new) == expected
}

impl Shared {
    /// `limits.hold` (#1511): whether the pause hook of a Claude agent waits. Sets or clears the
    /// pause mark of the terminal.
    pub(crate) fn limits_hold(&self, p: LimitsHold) -> ApiResult {
        let (account, running) = {
            let mut inner = lock(&self.inner);
            let info = &terminal_mut(&mut inner, &p.terminal_id)?.info;
            let account = info.account.clone();
            (
                account.unwrap_or_else(|| DEFAULT_ACCOUNT.to_owned()),
                info.status == TerminalStatus::Running,
            )
        };
        let answer = if running {
            self.hold_answer(&account, p.config_dir.as_deref())
        } else {
            LimitsHoldAnswer::Go { reason: None }
        };
        let paused = match &answer {
            LimitsHoldAnswer::Hold(paused) => Some(paused.clone()),
            LimitsHoldAnswer::Go { .. } => None,
        };
        let released = self.mark_paused(&p.terminal_id, &account, paused);
        Ok(serde_json::json!(if released {
            LimitsHoldAnswer::Go { reason: None }
        } else {
            answer
        }))
    }

    /// `limits.release` (#1512): the held agent of a terminal continues, and is not held again
    /// until the window it was held for resets. Nothing happens for a terminal that is not held.
    pub(crate) fn limits_release(&self, p: LimitsRelease) -> ApiResult {
        {
            let mut inner = lock(&self.inner);
            let entry = terminal_mut(&mut inner, &p.terminal_id)?;
            let Some(paused) = entry.info.paused.take() else {
                return Ok(serde_json::json!({}));
            };
            let mut holds = lock(&self.limits.holds);
            holds.asked.remove(&p.terminal_id);
            holds.released.insert(p.terminal_id, paused);
        }
        notify_declared(&mut lock(&self.subscribers), &Event::LimitsChanged {});
        Ok(serde_json::json!({}))
    }

    fn hold_answer(&self, account: &str, config_dir: Option<&str>) -> LimitsHoldAnswer {
        let go = LimitsHoldAnswer::Go { reason: None };
        let pause = limit_gate::pause_in(self.home.as_deref());
        let Some(home) = self.home.as_deref().filter(|_| pause.enabled) else {
            return go;
        };
        let mapped = logins(self, &[]).iter().any(|((agent, name), login)| {
            *agent == CLAUDE_AGENT && name == account && is_on(login, config_dir, home)
        });
        if !mapped {
            return go;
        }
        let snapshot = lock(&self.limits.state).snapshot();
        let found = snapshot.find(CLAUDE_AGENT, account);
        match limit_gate::hold(found, &pause.thresholds, now_millis()) {
            Ok(Some(paused)) => LimitsHoldAnswer::Hold(paused),
            Ok(None) => go,
            Err(why) => LimitsHoldAnswer::Go { reason: Some(why) },
        }
    }

    /// Sets or clears the pause mark; true when the user released the terminal, which is then not
    /// marked.
    fn mark_paused(&self, terminal_id: &str, account: &str, mut paused: Option<Paused>) -> bool {
        let thresholds = limit_gate::pause_in(self.home.as_deref()).thresholds;
        let snapshot = lock(&self.limits.state).snapshot();
        let found = snapshot.find(CLAUDE_AGENT, account);
        let released;
        {
            let mut inner = lock(&self.inner);
            let Ok(entry) = terminal_mut(&mut inner, terminal_id) else {
                return false;
            };
            let mut holds = lock(&self.limits.holds);
            released = holds
                .released
                .get(terminal_id)
                .is_some_and(|r| limit_gate::release_lasts(r, found, &thresholds, now_millis()));
            if released {
                paused = None;
            } else {
                holds.released.remove(terminal_id);
            }
            if paused.is_some() {
                holds.asked.insert(terminal_id.to_owned(), Instant::now());
            } else {
                holds.asked.remove(terminal_id);
            }
            if entry.info.paused == paused {
                return released;
            }
            entry.info.paused = paused;
        }
        notify_declared(&mut lock(&self.subscribers), &Event::LimitsChanged {});
        released
    }

    /// Clears the pause marks whose hook no longer asks.
    fn expire_holds(&self, now: Instant) {
        {
            let mut inner = lock(&self.inner);
            let mut holds = lock(&self.limits.holds);
            let before = holds.asked.len();
            holds
                .asked
                .retain(|_, asked| now.saturating_duration_since(*asked) < HOLD_EXPIRES);
            if holds.asked.len() == before {
                return;
            }
            for entry in &mut inner.terminals {
                if !holds.asked.contains_key(&entry.info.id) {
                    entry.info.paused = None;
                }
            }
        }
        notify_declared(&mut lock(&self.subscribers), &Event::LimitsChanged {});
    }
}

pub(crate) fn dispatch(shared: &Shared, request: &Request) -> ApiResult {
    match request.method.as_str() {
        "limits.get" => Ok(serde_json::json!(shared.readings())),
        "limits.hold" => shared.limits_hold(parsed(request)?),
        "limits.release" => shared.limits_release(parsed(request)?),
        "limits.report" => shared.limits_report(parsed(request)?),
        "limits.spend" => shared.limits_spend(&parsed(request)?),
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

/// Starts the poller thread.
pub(crate) fn spawn_poller(shared: &Arc<Shared>) {
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        loop {
            thread::park_timeout(SWEEP);
            shared.limits_sweep(Instant::now());
        }
    });
}

impl crate::Server {
    /// One look at the accounts (#1509); `serve` runs it on a timer, tests call it themselves.
    /// Take it before `serve`.
    pub fn limits_sweeper(&self) -> impl Fn(Instant) + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move |now| shared.limits_sweep(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(percent: f64) -> Vec<Window> {
        vec![Window {
            label: "5h".into(),
            used_percent: Some(percent),
            resets_at: Some("2026-12-06T20:00:00Z".into()),
        }]
    }

    fn logins3() -> Vec<(Account, Login)> {
        vec![
            (claude("work"), Login::Dir("/w".into())),
            (claude("home"), Login::Dir("/h".into())),
            (claude(DEFAULT_ACCOUNT), Login::Default),
        ]
    }

    fn names(v: Vec<(Account, Login)>) -> Vec<String> {
        v.into_iter().map(|((_, n), _)| n).collect()
    }

    #[test]
    fn only_accounts_with_a_running_agent_are_in_use_without_a_client() {
        let used = in_use(logins3(), &[claude("work"), claude("ghost")], false);
        assert_eq!(names(used), ["work"]);
        assert!(in_use(logins3(), &[], false).is_empty());
    }

    #[test]
    fn a_copilot_agent_is_on_the_default_login_only() {
        let default = || DEFAULT_ACCOUNT.to_owned();
        let of = |agent, account| account_of(agent, account, None);
        assert_eq!(of("copilot", None), Some((COPILOT_AGENT, default())));
        assert_eq!(of("copilot", Some("work")), None);
        assert_eq!(of("copilot", Some(DEFAULT_ACCOUNT)), None);
        assert_eq!(of("claude", None), Some((CLAUDE_AGENT, default())));
        assert_eq!(of("codex", None), None);
        assert_eq!(of("opencode", None), None);
        assert_eq!(
            account_of("opencode", None, Some("openai")),
            Some((OPENCODE_AGENT, "openai".to_owned()))
        );
    }

    #[test]
    fn an_agent_is_on_an_account_only_with_its_directory() {
        let home = Path::new("/home/u");
        let work = Login::Dir("/home/u/work".into());
        assert!(is_on(&work, Some("/home/u/work/"), home));
        assert!(!is_on(&work, None, home));
        assert!(is_on(&Login::Default, None, home));
        assert!(is_on(&Login::Default, Some("/home/u/.claude"), home));
        assert!(!is_on(&Login::Default, Some("/home/u/work"), home));
    }

    #[test]
    fn a_connected_client_puts_every_account_in_use() {
        assert_eq!(names(in_use(logins3(), &[], true)).len(), 3);
    }

    #[test]
    fn a_success_stores_the_reading_and_waits_five_minutes() {
        let mut s = State::default();
        let t0 = Instant::now();
        assert!(s.due(&claude("a"), t0));
        assert!(s.apply(&claude("a"), Ok(windows(40.0)), t0, 7));
        assert!(!s.due(&claude("a"), t0 + Duration::from_secs(299)));
        assert!(s.due(&claude("a"), t0 + INTERVAL));
        let snap = s.snapshot();
        assert_eq!(snap.accounts[0].readings[0].window, "five_hour");
        assert_eq!(snap.accounts[0].readings[0].read_at, 7);
    }

    #[test]
    fn an_unchanged_reading_is_no_change_but_a_new_one_is() {
        let mut s = State::default();
        let t = Instant::now();
        assert!(s.apply(&claude("a"), Ok(windows(40.0)), t, 1));
        assert!(!s.apply(&claude("a"), Ok(windows(40.0)), t, 2));
        assert_eq!(s.snapshot().accounts[0].readings[0].read_at, 2);
        assert!(s.apply(&claude("a"), Ok(windows(41.0)), t, 3));
    }

    #[test]
    fn a_failure_keeps_the_reading_and_records_the_error_once() {
        let mut s = State::default();
        let t = Instant::now();
        s.apply(&claude("a"), Ok(windows(40.0)), t, 1);
        assert!(s.apply(&claude("a"), Err("no Claude Code login found".into()), t, 2));
        assert!(!s.apply(&claude("a"), Err("no Claude Code login found".into()), t, 3));
        let a = &s.snapshot().accounts[0];
        assert_eq!(a.readings[0].read_at, 1);
        assert_eq!(a.error.as_deref(), Some("no Claude Code login found"));
        assert!(s.apply(&claude("a"), Ok(windows(40.0)), t, 4));
        assert_eq!(s.snapshot().accounts[0].error, None);
    }

    #[test]
    fn a_429_doubles_the_wait_up_to_half_an_hour_and_a_success_resets_it() {
        let mut s = State::default();
        let t = Instant::now();
        let busy = || Err("the usage request failed: curl: (22) 429".to_owned());
        let wait = |s: &State| s.accounts[&claude("a")].interval;
        s.apply(&claude("a"), busy(), t, 1);
        assert_eq!(wait(&s), Duration::from_secs(600));
        s.apply(&claude("a"), busy(), t, 2);
        assert_eq!(wait(&s), Duration::from_secs(1200));
        s.apply(&claude("a"), busy(), t, 3);
        assert_eq!(wait(&s), MAX_INTERVAL);
        s.apply(&claude("a"), busy(), t, 4);
        assert_eq!(wait(&s), MAX_INTERVAL);
        assert!(!s.due(&claude("a"), t + Duration::from_secs(1799)));
        s.apply(&claude("a"), Ok(windows(1.0)), t, 5);
        assert_eq!(wait(&s), INTERVAL);
    }

    #[test]
    fn a_refused_login_does_not_back_off() {
        let mut s = State::default();
        let t = Instant::now();
        s.apply(
            &claude("a"),
            Err(
                "the usage request failed: curl: (22) The requested URL returned error: 401".into(),
            ),
            t,
            1,
        );
        assert_eq!(s.accounts[&claude("a")].interval, INTERVAL);
    }
}
