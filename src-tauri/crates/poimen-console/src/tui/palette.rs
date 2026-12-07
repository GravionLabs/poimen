//! The command palette of the TUI (prefix, then the `palette` key): a filterable list of what the
//! TUI can do besides prefix keys, and the small dialogs behind an entry (a directory with
//! completion, a name, a confirmation, the trust question, the issue and mode of a task).
//!
//! This is the pure part: [`Palette`] is the state, `key` turns a key into a [`Out`] (close,
//! or a [`Command`] the TUI carries out against the server), `view` paints it. Nothing here talks
//! to the server or the disk, except the directory completion (`dirs`). The list is ranked by
//! [`super::fuzzy`] and by what was used last (`super::recent` keeps that on disk).

use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use poimen_core::github::OpenIssue;
use poimen_core::project::{Entries, Entry, Target};
use poimen_core::worktree::Issue;

use super::fuzzy::fuzzy_match;
use super::recent::Used;

mod dirs;
mod view;

use dirs::common_prefix;
pub use dirs::{complete_dirs, expand_home, space_name_of};
pub use view::{Lines, draw};

/// What an entry of the list does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    NewSpace,
    RenameSpace,
    CloseSpace,
    NewTab,
    RenameTerminal,
    CloseTerminal,
    Project(Entry),
    StartTask,
}

impl Action {
    /// What the recently used list remembers: the action, not its label.
    pub fn key(&self) -> String {
        match self {
            Action::NewSpace => "space:new".into(),
            Action::RenameSpace => "space:rename".into(),
            Action::CloseSpace => "space:close".into(),
            Action::NewTab => "tab:new".into(),
            Action::RenameTerminal => "terminal:rename".into(),
            Action::CloseTerminal => "terminal:close".into(),
            Action::StartTask => "task:start".into(),
            Action::Project(Entry::Command { name }) => format!("project:{name}"),
            Action::Project(Entry::Preset { name }) => format!("preset:{name}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub action: Action,
}

/// What the entries of the list depend on.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// A space is focused: renaming and closing it make sense.
    pub space: bool,
    /// A terminal is focused.
    pub terminal: bool,
    /// The names in the project file of the focused space's repository.
    pub project: Entries,
}

/// The entries of the list, in the order they are shown without a filter.
pub fn items(ctx: &Context) -> Vec<Item> {
    let item = |label: &str, action| Item {
        label: label.to_owned(),
        action,
    };
    let mut out = vec![item("Space: New", Action::NewSpace)];
    if ctx.space {
        out.push(item("Space: Rename", Action::RenameSpace));
        out.push(item("Space: Close", Action::CloseSpace));
        out.push(item("Tab: New", Action::NewTab));
    }
    if ctx.terminal {
        out.push(item("Terminal: Rename", Action::RenameTerminal));
        out.push(item("Terminal: Close", Action::CloseTerminal));
    }
    if ctx.space {
        out.push(item("Task: Start from issue", Action::StartTask));
        for c in &ctx.project.commands {
            let target = match c.target {
                Target::Agent => " (agent)",
                Target::Terminal => "",
            };
            out.push(Item {
                label: format!("Project: {}{target}", c.name),
                action: Action::Project(Entry::Command {
                    name: c.name.clone(),
                }),
            });
        }
        for p in &ctx.project.presets {
            out.push(Item {
                label: format!("Preset: {p}"),
                action: Action::Project(Entry::Preset { name: p.clone() }),
            });
        }
    }
    out
}

/// The entries that match `query`, best first, as indices of `items` with the matched characters
/// of their labels. `recent` (keys, last used first) breaks ties of the score, so it orders the
/// whole list without a query; the order of `items` breaks the rest.
pub fn rank(items: &[Item], query: &str, recent: &[String]) -> Vec<(usize, Vec<usize>)> {
    let mut found: Vec<(f64, usize, usize, Vec<usize>)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let m = fuzzy_match(query, &item.label)?;
            let key = item.action.key();
            let age = recent.iter().position(|k| *k == key).unwrap_or(usize::MAX);
            Some((m.score, age, i, m.positions))
        })
        .collect();
    found.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| (a.1, a.2).cmp(&(b.1, b.2)))
    });
    found.into_iter().map(|(_, _, i, p)| (i, p)).collect()
}

/// The issue search: indices of `labels` that match `query`: every whitespace-separated word of the query is a
/// case-insensitive substring of the label. An empty query matches everything. Order is kept.
pub fn filter(labels: &[String], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    labels
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let l = l.to_lowercase();
            words.iter().all(|w| l.contains(w))
        })
        .map(|(i, _)| i)
        .collect()
}

/// What the user answered to the trust question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustChoice {
    /// Run the commands; valid for the shown hash.
    Trust,
    /// Build without the project's commands.
    Without,
}

/// The trust question as shown: the project file's hash and every command in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustPrompt {
    pub root: String,
    pub hash: String,
    /// `what: command` per line.
    pub commands: Vec<String>,
}

/// What the TUI carries out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    NewSpace {
        cwd: String,
    },
    RenameSpace(String),
    CloseSpace,
    NewTab,
    RenameTerminal(String),
    CloseTerminal,
    Project(Entry),
    /// Read the open issues and task modes of the focused space's repository.
    LoadIssues,
    StartTask {
        issue: Issue,
        mode: String,
    },
    Answer(TrustChoice),
}

/// The result of a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    Close,
    Run(Command),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    NewSpace,
    RenameSpace,
    RenameTerminal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum View {
    List,
    Input {
        ask: Ask,
        text: String,
        /// Completions of a directory input.
        completions: Vec<String>,
        chosen: usize,
        /// The text is a suggestion: the first typed character replaces it (a directory input
        /// starts in the parent of the focused space), editing keys keep it.
        fresh: bool,
    },
    Confirm {
        text: String,
        then: Command,
    },
    Trust(TrustPrompt),
    /// Something runs in the background (reading issues, creating the worktree).
    Busy(String),
    Issues {
        all: Vec<OpenIssue>,
        modes: Vec<String>,
        query: String,
        selected: usize,
    },
    Modes {
        issue: Issue,
        modes: Vec<String>,
        selected: usize,
    },
}

#[derive(Debug, Clone)]
pub struct Palette {
    items: Vec<Item>,
    query: String,
    selected: usize,
    view: View,
    home: Option<PathBuf>,
    /// The focused space's directory and name, the defaults of the inputs.
    space_cwd: String,
    space_name: String,
    terminal_name: String,
    /// Keys of the recently used entries, last used first.
    recent: Vec<String>,
    /// The key of the entry that was picked from the list.
    picked: Option<String>,
}

/// The longest entry list the dialog shows.
const MAX_ROWS: usize = 10;

impl Palette {
    pub fn open(
        ctx: &Context,
        home: Option<&Path>,
        space: (&str, &str),
        terminal_name: &str,
    ) -> Self {
        Self {
            items: items(ctx),
            query: String::new(),
            selected: 0,
            view: View::List,
            home: home.map(Path::to_path_buf),
            space_cwd: space.0.to_owned(),
            space_name: space.1.to_owned(),
            terminal_name: terminal_name.to_owned(),
            recent: Vec::new(),
            picked: None,
        }
    }

    /// Puts the recently used entries first (`recent`: their keys, last used first).
    pub fn with_recent(mut self, recent: Vec<String>) -> Self {
        self.recent = recent;
        self
    }

    /// What to remember once the command of the picked entry was started.
    pub fn used(&self) -> Option<Used> {
        let key = self.picked.clone()?;
        let of_project = key.starts_with("project:") || key.starts_with("preset:");
        Some(Used {
            dir: of_project.then(|| self.space_cwd.clone()),
            key,
        })
    }

    /// The keys of every entry this palette offers.
    pub fn keys(&self) -> Vec<String> {
        self.items.iter().map(|i| i.action.key()).collect()
    }

    /// The visible entries for the current filter.
    pub fn matches(&self) -> Vec<&Item> {
        self.ranked()
            .into_iter()
            .map(|(i, _)| &self.items[i])
            .collect()
    }

    fn ranked(&self) -> Vec<(usize, Vec<usize>)> {
        rank(&self.items, &self.query, &self.recent)
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.view, View::Busy(_))
    }

    /// The picked entry is not started yet: something runs or the trust question is open.
    pub fn is_waiting(&self) -> bool {
        matches!(self.view, View::Busy(_) | View::Trust(_))
    }

    pub fn show_busy(&mut self, text: &str) {
        self.view = View::Busy(text.to_owned());
    }

    pub fn show_trust(&mut self, prompt: TrustPrompt) {
        self.view = View::Trust(prompt);
    }

    /// The issues and task modes arrived.
    pub fn show_issues(&mut self, all: Vec<OpenIssue>, modes: Vec<String>) {
        self.view = View::Issues {
            all,
            modes,
            query: String::new(),
            selected: 0,
        };
    }

    /// Text typed or pasted while the palette is open (a paste is one line).
    pub fn paste(&mut self, text: &str) {
        let line = text.lines().next().unwrap_or_default();
        for c in line.chars() {
            self.type_char(c);
        }
    }

    fn type_char(&mut self, c: char) {
        match &mut self.view {
            View::List => {
                self.query.push(c);
                self.selected = 0;
            }
            View::Input { text, fresh, .. } => {
                if std::mem::take(fresh) {
                    text.clear();
                }
                text.push(c);
            }
            View::Issues {
                query, selected, ..
            } => {
                query.push(c);
                *selected = 0;
            }
            _ => {}
        }
        self.refresh_completions();
    }

    fn refresh_completions(&mut self) {
        let home = self.home.clone();
        if let View::Input {
            ask: Ask::NewSpace,
            text,
            completions,
            chosen,
            ..
        } = &mut self.view
        {
            *completions = complete_dirs(text, home.as_deref(), MAX_ROWS);
            *chosen = 0;
        }
    }

    fn backspace(&mut self) {
        match &mut self.view {
            View::List => {
                self.query.pop();
                self.selected = 0;
            }
            View::Input { text, fresh, .. } => {
                *fresh = false;
                text.pop();
            }
            View::Issues {
                query, selected, ..
            } => {
                query.pop();
                *selected = 0;
            }
            _ => {}
        }
        self.refresh_completions();
    }

    fn clear_line(&mut self) {
        match &mut self.view {
            View::List => self.query.clear(),
            View::Input { text, .. } => text.clear(),
            View::Issues { query, .. } => query.clear(),
            _ => {}
        }
        self.selected = 0;
        self.refresh_completions();
    }

    /// The issues that match the typed text: a number (with or without `#`), or words of the
    /// title or labels.
    pub fn issue_matches(all: &[OpenIssue], query: &str) -> Vec<usize> {
        let labels: Vec<String> = all
            .iter()
            .map(|i| format!("#{} {} {}", i.number, i.title, i.labels.join(" ")))
            .collect();
        let q = query.trim();
        let num = q.strip_prefix('#').unwrap_or(q);
        if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
            let exact: Vec<usize> = all
                .iter()
                .enumerate()
                .filter(|(_, i)| i.number.to_string().starts_with(num))
                .map(|(i, _)| i)
                .collect();
            return exact;
        }
        filter(&labels, q)
    }

    fn move_selection(&mut self, delta: isize) {
        let len = match &self.view {
            View::List => self.matches().len(),
            View::Issues { all, query, .. } => Self::issue_matches(all, query).len(),
            View::Modes { modes, .. } => modes.len(),
            View::Input { completions, .. } => completions.len(),
            _ => return,
        };
        if len == 0 {
            return;
        }
        let step = |from: usize| (from as isize + delta).rem_euclid(len as isize) as usize;
        match &mut self.view {
            View::List => self.selected = step(self.selected),
            View::Issues { selected, .. } | View::Modes { selected, .. } => {
                *selected = step(*selected);
            }
            View::Input { chosen, .. } => *chosen = step(*chosen),
            _ => {}
        }
    }

    pub fn key(&mut self, key: &KeyEvent) -> Option<Out> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if matches!(self.view, View::Busy(_)) {
            return (key.code == KeyCode::Esc).then_some(Out::Close);
        }
        if let View::Trust(_) = &self.view {
            return match key.code {
                KeyCode::Char('t' | 'T') => Some(Out::Run(Command::Answer(TrustChoice::Trust))),
                KeyCode::Char('w' | 'W') => Some(Out::Run(Command::Answer(TrustChoice::Without))),
                KeyCode::Esc | KeyCode::Char('n' | 'N') => Some(Out::Close),
                _ => None,
            };
        }
        if let View::Confirm { then, .. } = &self.view {
            return match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => Some(Out::Run(then.clone())),
                KeyCode::Esc | KeyCode::Char('n' | 'N') => Some(Out::Close),
                _ => None,
            };
        }
        match key.code {
            KeyCode::Esc => Some(Out::Close),
            KeyCode::Up => {
                self.move_selection(-1);
                None
            }
            KeyCode::Down => {
                self.move_selection(1);
                None
            }
            KeyCode::Char('p') if ctrl => {
                self.move_selection(-1);
                None
            }
            KeyCode::Char('n') if ctrl => {
                self.move_selection(1);
                None
            }
            KeyCode::Char('u') if ctrl => {
                self.clear_line();
                None
            }
            KeyCode::Backspace => {
                self.backspace();
                None
            }
            KeyCode::Tab => {
                self.complete();
                None
            }
            KeyCode::Enter => self.enter(),
            KeyCode::Char(c) if !ctrl => {
                self.type_char(c);
                None
            }
            _ => None,
        }
    }

    /// Tab in a directory input: extends the text to the common prefix of the completions, and
    /// to the chosen one when there is nothing more in common.
    fn complete(&mut self) {
        let home = self.home.clone();
        let View::Input {
            ask: Ask::NewSpace,
            text,
            completions,
            chosen,
            fresh,
        } = &mut self.view
        else {
            return;
        };
        if completions.is_empty() {
            return;
        }
        let common = common_prefix(completions);
        let typed = expand_home(text, home.as_deref());
        let next = if common.chars().count() > typed.chars().count() {
            common
        } else {
            completions[*chosen % completions.len()].clone()
        };
        *fresh = false;
        *text = format!("{next}/");
        *completions = complete_dirs(text, home.as_deref(), MAX_ROWS);
        *chosen = 0;
    }

    fn enter(&mut self) -> Option<Out> {
        match &mut self.view {
            View::List => {
                let action = self
                    .matches()
                    .get(self.selected)
                    .map(|i| i.action.clone())?;
                self.picked = Some(action.key());
                self.start(action)
            }
            View::Input { ask, text, .. } => {
                let value = text.trim().to_owned();
                if value.is_empty() {
                    return None;
                }
                let command = match ask {
                    Ask::NewSpace => Command::NewSpace {
                        cwd: expand_home(&value, self.home.as_deref()),
                    },
                    Ask::RenameSpace => Command::RenameSpace(value),
                    Ask::RenameTerminal => Command::RenameTerminal(value),
                };
                Some(Out::Run(command))
            }
            View::Issues {
                all,
                modes,
                query,
                selected,
            } => {
                let at = *Self::issue_matches(all, query).get(*selected)?;
                let issue = Issue {
                    nr: all[at].number,
                    title: all[at].title.clone(),
                    url: all[at].url.clone(),
                };
                let modes = modes.clone();
                match modes.as_slice() {
                    [] => None,
                    [only] => Some(Out::Run(Command::StartTask {
                        issue,
                        mode: only.clone(),
                    })),
                    _ => {
                        self.view = View::Modes {
                            issue,
                            modes,
                            selected: 0,
                        };
                        None
                    }
                }
            }
            View::Modes {
                issue,
                modes,
                selected,
            } => Some(Out::Run(Command::StartTask {
                issue: issue.clone(),
                mode: modes.get(*selected)?.clone(),
            })),
            _ => None,
        }
    }

    fn start(&mut self, action: Action) -> Option<Out> {
        let input = |ask, text: String| View::Input {
            ask,
            text,
            completions: Vec::new(),
            chosen: 0,
            fresh: ask == Ask::NewSpace,
        };
        match action {
            Action::NewSpace => {
                let start = if self.space_cwd.is_empty() {
                    "~/".to_owned()
                } else {
                    let parent = Path::new(&self.space_cwd)
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    format!("{}/", parent.trim_end_matches('/'))
                };
                self.view = input(Ask::NewSpace, start);
                self.refresh_completions();
                None
            }
            Action::RenameSpace => {
                self.view = input(Ask::RenameSpace, self.space_name.clone());
                None
            }
            Action::RenameTerminal => {
                self.view = input(Ask::RenameTerminal, self.terminal_name.clone());
                None
            }
            Action::CloseSpace => {
                self.view = View::Confirm {
                    text: format!(
                        "Close space \"{}\" and all its terminals? [y/N]",
                        self.space_name
                    ),
                    then: Command::CloseSpace,
                };
                None
            }
            Action::CloseTerminal => {
                self.view = View::Confirm {
                    text: format!("Close terminal \"{}\"? [y/N]", self.terminal_name),
                    then: Command::CloseTerminal,
                };
                None
            }
            Action::NewTab => Some(Out::Run(Command::NewTab)),
            Action::Project(entry) => Some(Out::Run(Command::Project(entry))),
            Action::StartTask => {
                self.view = View::Busy("Reading the open issues…".into());
                Some(Out::Run(Command::LoadIssues))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::dirs::tests::Dirs;
    use super::*;
    use poimen_core::project::CommandInfo;

    fn ctx() -> Context {
        Context {
            space: true,
            terminal: true,
            project: Entries {
                commands: vec![
                    CommandInfo {
                        name: "test".into(),
                        target: Target::Terminal,
                    },
                    CommandInfo {
                        name: "review".into(),
                        target: Target::Agent,
                    },
                ],
                presets: vec!["duo".into()],
                locked: true,
            },
        }
    }

    fn press(p: &mut Palette, code: KeyCode) -> Option<Out> {
        p.key(&KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn type_text(p: &mut Palette, text: &str) {
        for c in text.chars() {
            press(p, KeyCode::Char(c));
        }
    }

    fn open(ctx: &Context) -> Palette {
        Palette::open(ctx, None, ("/work/app", "app"), "shell")
    }

    fn labels(p: &Palette) -> Vec<String> {
        p.matches().iter().map(|i| i.label.clone()).collect()
    }

    fn issue(n: u64, title: &str) -> OpenIssue {
        OpenIssue {
            number: n,
            title: title.into(),
            level: Some("pbi".into()),
            labels: vec!["pbi".into()],
            assignees: vec![],
            url: format!("https://github.com/o/r/issues/{n}"),
        }
    }

    #[test]
    fn the_list_has_the_space_terminal_and_project_entries() {
        assert_eq!(
            labels(&open(&ctx())),
            [
                "Space: New",
                "Space: Rename",
                "Space: Close",
                "Tab: New",
                "Terminal: Rename",
                "Terminal: Close",
                "Task: Start from issue",
                "Project: test",
                "Project: review (agent)",
                "Preset: duo",
            ]
        );
    }

    #[test]
    fn without_a_space_only_a_new_space_is_offered() {
        assert_eq!(labels(&open(&Context::default())), ["Space: New"]);
    }

    #[test]
    fn filtering_matches_characters_in_order_in_any_case() {
        let mut p = open(&ctx());
        type_text(&mut p, "SPcl");
        assert_eq!(labels(&p), ["Space: Close"]);
        let mut p = open(&ctx());
        type_text(&mut p, "zzz");
        assert!(p.matches().is_empty());
        assert_eq!(press(&mut p, KeyCode::Enter), None);
    }

    fn commands(names: &[&str]) -> Context {
        Context {
            space: true,
            terminal: false,
            project: Entries {
                commands: names
                    .iter()
                    .map(|n| CommandInfo {
                        name: (*n).into(),
                        target: Target::Terminal,
                    })
                    .collect(),
                presets: vec![],
                locked: false,
            },
        }
    }

    #[test]
    fn the_best_match_is_first_selected_and_highlighted() {
        let mut p = open(&commands(&["idle", "deliver-log", "dlq", "model"]));
        press(&mut p, KeyCode::Down);
        type_text(&mut p, "dl");
        let lines = p.lines();
        assert_eq!(
            lines.rows,
            [
                "Project: dlq",
                "Project: deliver-log",
                "Project: idle",
                "Project: model",
            ]
        );
        assert_eq!(lines.selected, 0);
        // The word starts of `deliver-log`, not the `l` of `deliver`.
        assert_eq!(lines.matched[1], [9, 17]);
    }

    #[test]
    fn equal_scores_keep_the_order_of_the_entries_unless_one_was_used() {
        let ctx = commands(&["aa-x", "aa-y"]);
        let mut p = open(&ctx);
        type_text(&mut p, "aa");
        assert_eq!(labels(&p)[..2], ["Project: aa-x", "Project: aa-y"]);
        let mut p = open(&ctx).with_recent(vec!["project:aa-y".into()]);
        type_text(&mut p, "aa");
        assert_eq!(labels(&p)[..2], ["Project: aa-y", "Project: aa-x"]);
        // A better score beats the last use.
        let mut p = open(&ctx).with_recent(vec!["project:aa-y".into()]);
        type_text(&mut p, "aax");
        assert_eq!(labels(&p), ["Project: aa-x"]);
        let mut p = open(&commands(&["model", "dlq"])).with_recent(vec!["project:model".into()]);
        type_text(&mut p, "dl");
        assert_eq!(labels(&p), ["Project: dlq", "Project: model"]);
    }

    #[test]
    fn without_a_query_the_used_entries_come_first_last_used_on_top() {
        let recent = ["preset:duo", "project:gone", "tab:new"].map(String::from);
        let p = open(&ctx()).with_recent(recent.to_vec());
        assert_eq!(
            labels(&p)[..4],
            ["Preset: duo", "Tab: New", "Space: New", "Space: Rename"]
        );
        assert_eq!(labels(&p).len(), 10);
        assert!(p.lines().matched.iter().all(Vec::is_empty));
    }

    #[test]
    fn the_picked_entry_is_what_gets_remembered() {
        let mut p = open(&ctx());
        assert_eq!(p.used(), None);
        type_text(&mut p, "review");
        press(&mut p, KeyCode::Enter);
        assert_eq!(
            p.used(),
            Some(Used {
                key: "project:review".into(),
                dir: Some("/work/app".into())
            })
        );
        let mut p = open(&ctx());
        press(&mut p, KeyCode::Enter);
        assert_eq!(
            p.used(),
            Some(Used {
                key: "space:new".into(),
                dir: None
            })
        );
    }

    #[test]
    fn backspace_and_ctrl_u_widen_the_filter_again() {
        let mut p = open(&ctx());
        type_text(&mut p, "preset");
        assert_eq!(labels(&p), ["Preset: duo"]);
        press(&mut p, KeyCode::Backspace);
        assert_eq!(p.query(), "prese");
        p.key(&KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(labels(&p).len(), 10);
    }

    #[test]
    fn arrows_move_the_selection_and_wrap() {
        let mut p = open(&ctx());
        // Up from the first entry wraps to the last: the preset.
        press(&mut p, KeyCode::Up);
        assert_eq!(
            press(&mut p, KeyCode::Enter),
            Some(Out::Run(Command::Project(Entry::Preset {
                name: "duo".into()
            })))
        );
        // Down moves on from the first entry.
        let mut p = open(&ctx());
        press(&mut p, KeyCode::Down);
        press(&mut p, KeyCode::Enter);
        assert_eq!(p.lines().title, "Rename space");
    }

    #[test]
    fn escape_closes() {
        let mut p = open(&ctx());
        assert_eq!(press(&mut p, KeyCode::Esc), Some(Out::Close));
    }

    #[test]
    fn a_project_entry_runs_the_entry() {
        let mut p = open(&ctx());
        type_text(&mut p, "review");
        assert_eq!(
            press(&mut p, KeyCode::Enter),
            Some(Out::Run(Command::Project(Entry::Command {
                name: "review".into()
            })))
        );
    }

    #[test]
    fn rename_asks_for_the_name_prefilled_and_sends_it() {
        let mut p = open(&ctx());
        type_text(&mut p, "spren");
        assert_eq!(press(&mut p, KeyCode::Enter), None);
        assert_eq!(p.lines().input.as_deref(), Some("app"));
        type_text(&mut p, "2");
        assert_eq!(
            press(&mut p, KeyCode::Enter),
            Some(Out::Run(Command::RenameSpace("app2".into())))
        );
        // An empty name is not sent.
        let mut p = open(&ctx());
        type_text(&mut p, "terren");
        press(&mut p, KeyCode::Enter);
        for _ in 0..5 {
            press(&mut p, KeyCode::Backspace);
        }
        assert_eq!(press(&mut p, KeyCode::Enter), None);
    }

    #[test]
    fn closing_asks_first() {
        let mut p = open(&ctx());
        type_text(&mut p, "spclo");
        assert_eq!(press(&mut p, KeyCode::Enter), None);
        assert!(p.lines().title.contains("Close space \"app\""));
        assert_eq!(press(&mut p, KeyCode::Char('x')), None);
        assert_eq!(
            press(&mut p, KeyCode::Char('y')),
            Some(Out::Run(Command::CloseSpace))
        );
        let mut p = open(&ctx());
        type_text(&mut p, "terclo");
        press(&mut p, KeyCode::Enter);
        assert_eq!(press(&mut p, KeyCode::Char('n')), Some(Out::Close));
    }

    #[test]
    fn new_space_completes_with_tab_and_sends_the_directory() {
        let d = Dirs::new();
        let base = d.0.display().to_string();
        let mut p = Palette::open(&ctx(), None, (&format!("{base}/beta"), "beta"), "sh");
        type_text(&mut p, "spnew");
        assert_eq!(press(&mut p, KeyCode::Enter), None);
        // Starts in the parent of the focused space.
        assert_eq!(p.lines().input, Some(format!("{base}/")));
        // The suggestion is replaced by the first typed character.
        type_text(&mut p, &format!("{base}/alp"));
        assert_eq!(p.lines().rows.len(), 2);
        // `alpha` and `alps` share `alp`: Tab adds nothing, so it takes the chosen one.
        press(&mut p, KeyCode::Down);
        press(&mut p, KeyCode::Tab);
        assert_eq!(p.lines().input, Some(format!("{base}/alps/")));
        assert_eq!(
            press(&mut p, KeyCode::Enter),
            Some(Out::Run(Command::NewSpace {
                cwd: format!("{base}/alps/")
            }))
        );
        assert_eq!(space_name_of(&format!("{base}/alps/")), "alps");
    }

    #[test]
    fn tab_extends_to_the_common_prefix() {
        let d = Dirs::new();
        let base = d.0.display().to_string();
        let mut p = Palette::open(&ctx(), None, (&format!("{base}/beta"), "beta"), "sh");
        type_text(&mut p, "spnew");
        press(&mut p, KeyCode::Enter);
        type_text(&mut p, &format!("{base}/a"));
        press(&mut p, KeyCode::Tab);
        assert_eq!(p.lines().input, Some(format!("{base}/alp/")));
    }

    #[test]
    fn the_trust_question_answers_with_t_w_or_cancels() {
        let prompt = TrustPrompt {
            root: "/work/app".into(),
            hash: "ab12".into(),
            commands: vec!["setup: make deps".into()],
        };
        let ask = || {
            let mut p = open(&ctx());
            p.show_trust(prompt.clone());
            p
        };
        let mut p = ask();
        let lines = p.lines();
        assert!(lines.title.contains("[t] trust"));
        assert_eq!(lines.rows, ["/work/app", "hash ab12", "setup: make deps"]);
        assert_eq!(press(&mut p, KeyCode::Char('x')), None);
        assert_eq!(
            press(&mut p, KeyCode::Char('t')),
            Some(Out::Run(Command::Answer(TrustChoice::Trust)))
        );
        assert_eq!(
            press(&mut ask(), KeyCode::Char('w')),
            Some(Out::Run(Command::Answer(TrustChoice::Without)))
        );
        assert_eq!(press(&mut ask(), KeyCode::Esc), Some(Out::Close));
        // Enter is not an answer: trusting needs a deliberate key.
        assert_eq!(press(&mut ask(), KeyCode::Enter), None);
    }

    #[test]
    fn start_task_loads_issues_filters_them_and_picks_a_mode() {
        let mut p = open(&ctx());
        type_text(&mut p, "task");
        assert_eq!(
            press(&mut p, KeyCode::Enter),
            Some(Out::Run(Command::LoadIssues))
        );
        assert!(p.is_busy());
        p.show_issues(
            vec![
                issue(12, "Add picker"),
                issue(40, "Fix the bug"),
                issue(120, "Docs"),
            ],
            vec!["agent".into(), "shell".into()],
        );
        assert_eq!(p.lines().rows.len(), 3);
        type_text(&mut p, "#12");
        // A number matches by prefix: 12 and 120.
        assert_eq!(p.lines().rows.len(), 2);
        press(&mut p, KeyCode::Down);
        assert_eq!(press(&mut p, KeyCode::Enter), None);
        assert_eq!(p.lines().rows, ["agent", "shell"]);
        press(&mut p, KeyCode::Down);
        assert_eq!(
            press(&mut p, KeyCode::Enter),
            Some(Out::Run(Command::StartTask {
                issue: Issue {
                    nr: 120,
                    title: "Docs".into(),
                    url: "https://github.com/o/r/issues/120".into()
                },
                mode: "shell".into()
            }))
        );
    }

    #[test]
    fn one_mode_is_not_asked_and_words_filter_the_titles() {
        let mut p = open(&ctx());
        type_text(&mut p, "task");
        press(&mut p, KeyCode::Enter);
        p.show_issues(
            vec![issue(12, "Add picker"), issue(40, "Fix the bug")],
            vec!["agent".into()],
        );
        type_text(&mut p, "BUG");
        assert_eq!(p.lines().rows, ["#40 [pbi] Fix the bug"]);
        let out = press(&mut p, KeyCode::Enter);
        assert!(matches!(
            out,
            Some(Out::Run(Command::StartTask { ref mode, .. })) if mode == "agent"
        ));
    }

    #[test]
    fn no_matching_issue_and_no_mode_do_nothing() {
        let mut p = open(&ctx());
        p.show_issues(vec![issue(1, "a")], vec![]);
        assert_eq!(press(&mut p, KeyCode::Enter), None);
        let mut p = open(&ctx());
        p.show_issues(vec![issue(1, "a")], vec!["agent".into()]);
        type_text(&mut p, "zzz");
        assert_eq!(press(&mut p, KeyCode::Enter), None);
    }

    #[test]
    fn while_busy_only_escape_works() {
        let mut p = open(&ctx());
        p.show_busy("Creating the worktree…");
        assert_eq!(press(&mut p, KeyCode::Char('a')), None);
        assert_eq!(press(&mut p, KeyCode::Enter), None);
        assert_eq!(press(&mut p, KeyCode::Esc), Some(Out::Close));
    }

    #[test]
    fn paste_goes_into_the_filter_as_one_line() {
        let mut p = open(&ctx());
        p.paste("close sp\nignored");
        assert_eq!(p.query(), "close sp");
    }
}
