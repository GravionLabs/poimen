//! The spend per API-key budget (#1809, ADR 0033): opencode's plugin reports the cost of each
//! completed message (`limits.spend`); the sums of the current day and month are the windows of the
//! account `opencode`/`<provider>`. They are kept in `spend.json` beside `server.json`.
//!
//! A message counts once. The ids of a period are kept up to [`MAX_MESSAGES`]; below that, and for
//! messages of an earlier period, the completion time decides.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use poimen_core::budgets::{self, Budget, Period};
use poimen_protocol::{AccountLimits, Event, LimitReading, LimitsSpend, OPENCODE_AGENT};
use serde::{Deserialize, Serialize};

use super::same;
use crate::{ApiResult, Shared, invalid, lock, notify_declared, store};

const FILE: &str = "spend.json";
/// Most message ids kept per sum.
const MAX_MESSAGES: usize = 2000;
/// The longest message id and provider in bytes.
const MAX_NAME: usize = 256;

/// What was spent of one budget in one period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Sum {
    provider: String,
    period: Period,
    /// [`budgets::Span::key`] of the period.
    key: String,
    /// US dollars.
    spent: f64,
    /// Completion time of the newest message whose id was dropped; nothing up to it counts anymore.
    #[serde(default)]
    floor: u64,
    /// The messages in `spent`: id and completion time.
    messages: BTreeMap<String, u64>,
}

impl Sum {
    fn is_of(&self, budget: &Budget) -> bool {
        self.provider == budget.provider && self.period == budget.period
    }

    fn is_current(&self, now_ms: u64) -> bool {
        self.period
            .span(now_ms)
            .is_some_and(|span| span.key == self.key)
    }

    /// Adds a message completed at `at`; false when it is counted already.
    fn add(&mut self, message: &LimitsSpend, at: u64) -> bool {
        let spent = self.spent + message.cost;
        if at <= self.floor || self.messages.contains_key(&message.message_id) || !spent.is_finite()
        {
            return false;
        }
        self.spent = spent;
        self.messages.insert(message.message_id.clone(), at);
        if self.messages.len() > MAX_MESSAGES {
            let oldest = self.messages.iter().min_by_key(|(_, at)| **at);
            if let Some((id, at)) = oldest.map(|(id, at)| (id.clone(), *at)) {
                self.messages.remove(&id);
                self.floor = self.floor.max(at);
            }
        }
        true
    }
}

#[derive(Default)]
struct State {
    sums: Vec<Sum>,
    /// The budgets of the last config that could be read; `None` before one.
    budgets: Option<Vec<Budget>>,
    /// The accounts of the last `limits.changed`.
    announced: Vec<AccountLimits>,
}

impl State {
    /// Reads the budgets; a config that does not parse keeps the last ones.
    fn read_budgets(&mut self, home: Option<&Path>) {
        if let Some(budgets) = home.and_then(budgets::budgets_in) {
            self.budgets = Some(budgets);
        }
    }

    /// Drops the sums of ended periods and of removed budgets; true when there were some.
    fn prune(&mut self, now_ms: u64) -> bool {
        let before = self.sums.len();
        let budgets = self.budgets.as_deref();
        self.sums.retain(|sum| {
            sum.is_current(now_ms) && budgets.is_none_or(|all| all.iter().any(|b| sum.is_of(b)))
        });
        self.sums.len() != before
    }

    /// Adds a message to the budgets of its provider whose current period it was completed in;
    /// true when a sum changed. The sums are pruned.
    fn add(&mut self, message: &LimitsSpend, now_ms: u64) -> bool {
        // A time ahead of the clock counts as now.
        let at = message.completed_at.min(now_ms);
        let mut changed = false;
        for budget in self.budgets.as_deref().unwrap_or_default() {
            if budget.provider != message.provider {
                continue;
            }
            let (Some(span), Some(of)) = (budget.period.span(now_ms), budget.period.span(at))
            else {
                continue;
            };
            if span.key != of.key {
                continue;
            }
            let i = self
                .sums
                .iter()
                .position(|s| s.is_of(budget))
                .unwrap_or_else(|| {
                    self.sums.push(Sum {
                        provider: budget.provider.clone(),
                        period: budget.period,
                        key: span.key,
                        spent: 0.0,
                        floor: 0,
                        messages: BTreeMap::new(),
                    });
                    self.sums.len() - 1
                });
            changed |= self.sums[i].add(message, at);
        }
        changed
    }

    /// The accounts of the budgets, by provider; a day before a month.
    fn accounts(&self, now_ms: u64) -> Vec<AccountLimits> {
        let mut budgets: Vec<&Budget> = self.budgets.iter().flatten().collect();
        budgets.sort_by_key(|b| (&b.provider, b.period));
        let mut out: Vec<AccountLimits> = Vec::new();
        for budget in budgets {
            let Some(span) = budget.period.span(now_ms) else {
                continue;
            };
            let sum = self
                .sums
                .iter()
                .find(|s| s.is_of(budget) && s.key == span.key);
            let reading = LimitReading {
                agent: OPENCODE_AGENT.to_owned(),
                account: budget.provider.clone(),
                window: budget.period.window().to_owned(),
                utilization: Some(sum.map_or(0.0, |s| s.spent) / budget.amount),
                resets_at: Some(span.resets_at),
                read_at: now_ms,
            };
            match out.last_mut().filter(|a| a.account == budget.provider) {
                Some(account) => account.readings.push(reading),
                None => out.push(AccountLimits {
                    agent: OPENCODE_AGENT.to_owned(),
                    account: budget.provider.clone(),
                    readings: vec![reading],
                    error: None,
                }),
            }
        }
        out
    }

    /// Notes the accounts as announced; true when they say something new.
    fn announce(&mut self, now_ms: u64) -> bool {
        let accounts = self.accounts(now_ms);
        let unchanged = accounts.len() == self.announced.len()
            && accounts
                .iter()
                .zip(&self.announced)
                .all(|(a, b)| a.account == b.account && same(&a.readings, &b.readings));
        self.announced = accounts;
        !unchanged
    }
}

/// The sums and their file.
pub(super) struct Spend {
    file: PathBuf,
    state: Mutex<State>,
}

impl Spend {
    /// Reads the file beside `state_file`; one that cannot be read counts as empty and is logged.
    pub(super) fn load(state_file: &Path) -> Self {
        let file = state_file.with_file_name(FILE);
        let sums = read(&file).unwrap_or_else(|why| {
            let message = format!("{} counts as empty: {why}", file.display());
            crate::log::line(&crate::log::path(state_file), "limits", &message);
            Vec::new()
        });
        Self {
            file,
            state: Mutex::new(State {
                sums,
                ..State::default()
            }),
        }
    }

    fn save(&self, state: &State) -> std::io::Result<()> {
        let data = serde_json::to_vec(&state.sums).map_err(std::io::Error::other)?;
        let _writing = crate::sealed::writing(&self.file)?;
        if let Some(dir) = self.file.parent() {
            store::create_private_dir(dir)?;
        }
        let tmp = self.file.with_extension("json.tmp");
        store::write_private(&tmp, &data)?;
        std::fs::rename(&tmp, &self.file)
    }
}

fn read(file: &Path) -> Result<Vec<Sum>, String> {
    let data = match std::fs::read(file) {
        Ok(data) => data,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let sums: Vec<Sum> = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if sums.iter().any(|s| s.spent < 0.0) {
        return Err("a negative spend".into());
    }
    Ok(sums)
}

impl Shared {
    /// `limits.spend`.
    pub(super) fn limits_spend(&self, message: &LimitsSpend) -> ApiResult {
        let named = |s: &str| !s.is_empty() && s.len() <= MAX_NAME;
        if !named(&message.message_id) || !named(&message.provider) {
            return Err(invalid("message_id and provider must be 1 to 256 bytes"));
        }
        if !message.cost.is_finite() || message.cost < 0.0 {
            return Err(invalid("cost must be a number not below 0"));
        }
        self.spend_update(Some(message));
        if let Some(terminal_id) = &message.terminal_id {
            self.note_provider(terminal_id, &message.provider);
        }
        Ok(serde_json::json!({}))
    }

    /// Adds `message`, follows the config and the clock, and tells the subscribers what changed.
    pub(super) fn spend_update(&self, message: Option<&LimitsSpend>) {
        let now = self.clock_ms();
        let changed = {
            let mut state = lock(&self.limits.spend.state);
            state.read_budgets(self.home.as_deref());
            let mut dirty = state.prune(now);
            if let Some(message) = message {
                dirty |= state.add(message, now);
            }
            // The sums in memory count on when this fails; the next write has them too.
            if dirty && let Err(e) = self.limits.spend.save(&state) {
                self.log("limits", &format!("cannot write {FILE}: {e}"));
            }
            state.announce(now)
        };
        if changed {
            notify_declared(&mut lock(&self.subscribers), &Event::LimitsChanged {});
        }
    }

    /// The accounts of the budgets now.
    pub(super) fn spend_accounts(&self) -> Vec<AccountLimits> {
        let mut state = lock(&self.limits.spend.state);
        state.read_budgets(self.home.as_deref());
        state.accounts(self.clock_ms())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, cost: f64, completed_at: u64) -> LimitsSpend {
        LimitsSpend {
            message_id: id.into(),
            provider: "anthropic".into(),
            cost,
            completed_at,
            terminal_id: None,
        }
    }

    #[test]
    fn the_ids_are_bounded_and_a_dropped_one_still_counts_once() {
        let mut sum = Sum {
            provider: "anthropic".into(),
            period: Period::Month,
            key: "2026-12".into(),
            spent: 0.0,
            floor: 0,
            messages: BTreeMap::new(),
        };
        for i in 1..=2001_u64 {
            assert!(sum.add(&message(&format!("m{i}"), 1.0, i), i));
        }
        assert_eq!((sum.messages.len(), sum.floor), (2000, 1));
        assert!(!sum.messages.contains_key("m1"));
        assert!(!sum.add(&message("m1", 1.0, 1), 1));
        assert_eq!(sum.spent, 2001.0);
    }

    #[test]
    fn a_sum_that_is_no_number_is_never_stored() {
        let mut state = State {
            budgets: Some(vec![Budget {
                provider: "anthropic".into(),
                amount: 1.0,
                period: Period::Month,
            }]),
            ..State::default()
        };
        assert!(state.add(&message("a", f64::MAX, 5), 5));
        assert!(!state.add(&message("b", f64::MAX, 6), 6));
        assert_eq!(state.sums[0].spent, f64::MAX);
    }

    #[test]
    fn sums_stay_while_the_config_could_not_be_read() {
        let now = 1_797_336_000_000;
        let mut state = State {
            budgets: Some(vec![Budget {
                provider: "anthropic".into(),
                amount: 1.0,
                period: Period::Month,
            }]),
            ..State::default()
        };
        state.add(&message("a", 1.0, now), now);
        state.budgets = None;
        assert!(!state.prune(now));
        state.budgets = Some(Vec::new());
        assert!(state.prune(now));
        assert!(state.sums.is_empty());
    }
}
