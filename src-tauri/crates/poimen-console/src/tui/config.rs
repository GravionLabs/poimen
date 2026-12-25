//! What the TUI reads from the user config (`~/.config/poimen/config.json`, ADR 0006): the prefix
//! key (`console.prefix`), the keys after it (`console.keys`), the sidebar rows (`sidebar.rows`,
//! parsed by `poimen_core::settings`) and the color scheme (`colorSchema`, a user scheme of
//! `~/.config/poimen/themes`). Invalid entries warn and keep the default.

use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use poimen_core::schemes::Scheme;
use poimen_core::settings::{
    SidebarRows, SidebarSort, resolve_group_worktrees, resolve_sidebar_rows, resolve_sidebar_sort,
};

use serde_json::Value;

/// A key with modifiers, written like `C-b`, `ctrl+b`, `M-x`, `d` or `up`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySpec {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

impl KeySpec {
    pub const fn ctrl(c: char) -> Self {
        Self {
            code: KeyCode::Char(c),
            mods: KeyModifiers::CONTROL,
        }
    }

    pub const fn plain(code: KeyCode) -> Self {
        Self {
            code,
            mods: KeyModifiers::NONE,
        }
    }

    /// Parses `C-b`, `Ctrl+B`, `alt-x`, `S-tab`, `d`, `up`, `pagedown`, `space`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("empty key".into());
        }
        // Everything before the last character (on a char boundary, the key may be non-ASCII).
        let mut head = text.chars();
        head.next_back();
        let sep = if head.as_str().contains('+') {
            '+'
        } else {
            '-'
        };
        let mut parts: Vec<&str> = text.split(sep).collect();
        // `C--` and `C-+`: the key is the separator itself.
        if parts.len() > 1 && parts.last() == Some(&"") {
            parts.pop();
            if parts.last() == Some(&"") {
                parts.pop();
            }
            parts.push(if sep == '+' { "+" } else { "-" });
        }
        let (key, modifiers) = parts.split_last().ok_or("empty key")?;
        let mut mods = KeyModifiers::NONE;
        for m in modifiers {
            mods |= match m.to_ascii_lowercase().as_str() {
                "c" | "ctrl" | "control" => KeyModifiers::CONTROL,
                "m" | "alt" | "meta" | "a" => KeyModifiers::ALT,
                "s" | "shift" => KeyModifiers::SHIFT,
                other => return Err(format!("unknown modifier \"{other}\" in \"{text}\"")),
            };
        }
        let code = match key.to_ascii_lowercase().as_str() {
            "space" => KeyCode::Char(' '),
            "enter" | "return" => KeyCode::Enter,
            "tab" => KeyCode::Tab,
            "esc" | "escape" => KeyCode::Esc,
            "backspace" => KeyCode::Backspace,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "pageup" => KeyCode::PageUp,
            "pagedown" => KeyCode::PageDown,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            _ => {
                let mut chars = key.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if mods.contains(KeyModifiers::CONTROL) => {
                        KeyCode::Char(c.to_ascii_lowercase())
                    }
                    (Some(c), None) => KeyCode::Char(c),
                    _ => return Err(format!("unknown key \"{key}\" in \"{text}\"")),
                }
            }
        };
        if matches!(code, KeyCode::Char(_)) {
            mods.remove(KeyModifiers::SHIFT);
        }
        Ok(Self { code, mods })
    }

    /// Whether a pressed key is this one. Shift is ignored for characters (it is in the
    /// character already), and a control character is compared in lowercase.
    pub fn matches(&self, key: &KeyEvent) -> bool {
        match key.code {
            KeyCode::Char(c) => {
                let mut mods = key.modifiers;
                mods.remove(KeyModifiers::SHIFT);
                let c = if mods.contains(KeyModifiers::CONTROL) {
                    c.to_ascii_lowercase()
                } else {
                    c
                };
                self.code == KeyCode::Char(c) && self.mods == mods
            }
            code => self.code == code && self.mods == key.modifiers,
        }
    }

    /// The byte `poimen attach` filters for: the control character of a `Ctrl+<letter>` key.
    pub fn ctrl_byte(&self) -> Option<u8> {
        match self.code {
            KeyCode::Char(c) if self.mods == KeyModifiers::CONTROL && c.is_ascii_lowercase() => {
                Some(c as u8 & 0x1f)
            }
            _ => None,
        }
    }

    /// `C-b`, `M-x`, `d`, `up`.
    pub fn label(&self) -> String {
        let mut out = String::new();
        if self.mods.contains(KeyModifiers::CONTROL) {
            out.push_str("C-");
        }
        if self.mods.contains(KeyModifiers::ALT) {
            out.push_str("M-");
        }
        if self.mods.contains(KeyModifiers::SHIFT) {
            out.push_str("S-");
        }
        match self.code {
            KeyCode::Char(' ') => out.push_str("space"),
            KeyCode::Char(c) => out.push(c),
            KeyCode::Up => out.push('↑'),
            KeyCode::Down => out.push('↓'),
            KeyCode::Left => out.push('←'),
            KeyCode::Right => out.push('→'),
            other => out.push_str(&format!("{other}").to_lowercase()),
        }
        out
    }
}

/// The default prefix, `Ctrl+B` (ADR 0006).
pub const DEFAULT_PREFIX: KeySpec = KeySpec::ctrl('b');

/// The keys after the prefix (`console.keys`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    /// Leaves the TUI; the terminals keep running.
    pub detach: KeySpec,
    /// Shows or hides the sidebar.
    pub sidebar: KeySpec,
    /// Selects (and attaches to) the next terminal of the sidebar.
    pub next: KeySpec,
    /// Selects the previous terminal.
    pub previous: KeySpec,
    /// A new tab with a new terminal in the focused space.
    pub new_tab: KeySpec,
    pub next_tab: KeySpec,
    pub previous_tab: KeySpec,
    /// Closes the focused tab and its terminals.
    pub close_tab: KeySpec,
    pub split_right: KeySpec,
    pub split_down: KeySpec,
    /// Closes the focused pane's terminal.
    pub close_pane: KeySpec,
    /// Opens the command palette.
    pub palette: KeySpec,
    pub focus_left: KeySpec,
    pub focus_down: KeySpec,
    pub focus_up: KeySpec,
    pub focus_right: KeySpec,
    /// Moves the border of the focused pane.
    pub resize_left: KeySpec,
    pub resize_down: KeySpec,
    pub resize_up: KeySpec,
    pub resize_right: KeySpec,
    /// Opens the notification list.
    pub notifications: KeySpec,
}

fn chr(c: char) -> KeySpec {
    KeySpec::plain(KeyCode::Char(c))
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            detach: chr('d'),
            sidebar: chr('b'),
            next: KeySpec::plain(KeyCode::Down),
            previous: KeySpec::plain(KeyCode::Up),
            new_tab: chr('c'),
            next_tab: chr('n'),
            previous_tab: chr('p'),
            close_tab: chr('&'),
            split_right: chr('%'),
            split_down: chr('"'),
            close_pane: chr('x'),
            palette: chr(':'),
            focus_left: chr('h'),
            focus_down: chr('j'),
            focus_up: chr('k'),
            focus_right: chr('l'),
            resize_left: chr('H'),
            resize_down: chr('J'),
            resize_up: chr('K'),
            resize_right: chr('L'),
            notifications: chr('N'),
        }
    }
}

/// The action names of `console.keys`.
pub const KEY_ACTIONS: [&str; 21] = [
    "detach",
    "sidebar",
    "next",
    "previous",
    "new_tab",
    "next_tab",
    "previous_tab",
    "close_tab",
    "split_right",
    "split_down",
    "close_pane",
    "palette",
    "focus_left",
    "focus_down",
    "focus_up",
    "focus_right",
    "resize_left",
    "resize_down",
    "resize_up",
    "resize_right",
    "notifications",
];

impl Keys {
    fn slot(&mut self, action: &str) -> Option<&mut KeySpec> {
        Some(match action {
            "detach" => &mut self.detach,
            "sidebar" => &mut self.sidebar,
            "next" => &mut self.next,
            "previous" => &mut self.previous,
            "new_tab" => &mut self.new_tab,
            "next_tab" => &mut self.next_tab,
            "previous_tab" => &mut self.previous_tab,
            "close_tab" => &mut self.close_tab,
            "split_right" => &mut self.split_right,
            "split_down" => &mut self.split_down,
            "close_pane" => &mut self.close_pane,
            "palette" => &mut self.palette,
            "focus_left" => &mut self.focus_left,
            "focus_down" => &mut self.focus_down,
            "focus_up" => &mut self.focus_up,
            "focus_right" => &mut self.focus_right,
            "resize_left" => &mut self.resize_left,
            "resize_down" => &mut self.resize_down,
            "resize_up" => &mut self.resize_up,
            "resize_right" => &mut self.resize_right,
            "notifications" => &mut self.notifications,
            _ => return None,
        })
    }

    fn all(&self) -> Vec<KeySpec> {
        vec![
            self.detach,
            self.sidebar,
            self.next,
            self.previous,
            self.new_tab,
            self.next_tab,
            self.previous_tab,
            self.close_tab,
            self.split_right,
            self.split_down,
            self.close_pane,
            self.palette,
            self.focus_left,
            self.focus_down,
            self.focus_up,
            self.focus_right,
            self.resize_left,
            self.resize_down,
            self.resize_up,
            self.resize_right,
            self.notifications,
        ]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub prefix: KeySpec,
    pub keys: Keys,
    /// `None` per row type keeps the default lines of that type.
    pub rows: SidebarRows,
    /// `sidebar.sort`; `name` orders the spaces alphabetically, `manual` keeps the server order.
    pub sort: SidebarSort,
    /// `sidebar.groupWorktrees` (default true): spaces of linked worktrees below their repository.
    pub group_worktrees: bool,
    /// `sidebar.showBaseBranch` (default false): the `branch` token shows the base branch too (#711).
    pub show_base_branch: bool,
    /// The user scheme `colorSchema` names; `None` uses the colors of the local terminal.
    pub scheme: Option<Scheme>,
    pub warnings: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            prefix: KeySpec::default(),
            keys: Keys::default(),
            rows: SidebarRows::default(),
            sort: SidebarSort::default(),
            group_worktrees: true,
            show_base_branch: false,
            scheme: None,
            warnings: Vec::new(),
        }
    }
}

impl Default for KeySpec {
    fn default() -> Self {
        DEFAULT_PREFIX
    }
}

/// The config of the TUI from the parsed `config.json` and the user schemes.
pub fn parse(root: &Value, schemes: &[Scheme]) -> Config {
    let mut c = Config::default();
    if let Some(console) = root.get("console") {
        parse_console(console, &mut c);
    }
    if let Some(sidebar) = root.get("sidebar") {
        c.rows = resolve_sidebar_rows(sidebar, &mut c.warnings);
        c.sort = resolve_sidebar_sort(sidebar, &mut c.warnings);
        c.group_worktrees = resolve_group_worktrees(sidebar, &mut c.warnings);
        c.show_base_branch = sidebar.get("showBaseBranch") == Some(&Value::Bool(true));
    }
    if let Some(name) = scheme_name(root) {
        c.scheme = schemes.iter().find(|s| s.name == name).cloned();
    }
    c
}

fn parse_console(console: &Value, c: &mut Config) {
    let Some(console) = console.as_object() else {
        c.warnings.push("console must be an object".into());
        return;
    };
    match console.get("prefix") {
        None => {}
        Some(Value::String(s)) => match KeySpec::parse(s) {
            Ok(k) => c.prefix = k,
            Err(e) => c.warnings.push(format!("console.prefix: {e}; using C-b")),
        },
        Some(other) => c.warnings.push(format!(
            "console.prefix {other} must be a string; using C-b"
        )),
    }
    let Some(keys) = console.get("keys") else {
        return;
    };
    let Some(keys) = keys.as_object() else {
        c.warnings.push("console.keys must be an object".into());
        return;
    };
    let mut parsed = Keys::default();
    for (action, value) in keys {
        let Some(slot) = parsed.slot(action) else {
            c.warnings.push(format!(
                "console.keys.{action} is not a known action ({}); ignored",
                KEY_ACTIONS.join(", ")
            ));
            continue;
        };
        match value.as_str().map(KeySpec::parse) {
            Some(Ok(k)) => *slot = k,
            Some(Err(e)) => c
                .warnings
                .push(format!("console.keys.{action}: {e}; using the default")),
            None => c.warnings.push(format!(
                "console.keys.{action} must be a key string; using the default"
            )),
        }
    }
    let all = parsed.all();
    let clash = (0..all.len()).any(|i| all[i] == c.prefix || all[i + 1..].contains(&all[i]));
    if clash {
        c.warnings.push(
            "console.keys: two actions share a key, or one uses the prefix; using the default keys"
                .into(),
        );
    } else {
        c.keys = parsed;
    }
}

/// The scheme `colorSchema` asks for: the name, or of a light/dark pair the side `theme` picks
/// (`light`, else dark).
fn scheme_name(root: &Value) -> Option<String> {
    match root.get("colorSchema")? {
        Value::String(s) => Some(s.trim().to_owned()),
        Value::Object(pair) => {
            let side = if root.get("theme").and_then(Value::as_str) == Some("light") {
                "light"
            } else {
                "dark"
            };
            pair.get(side)
                .and_then(Value::as_str)
                .map(|s| s.trim().to_owned())
        }
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

/// The config under `home`; a missing or unreadable file is the default.
pub fn load(home: Option<&Path>) -> Config {
    try_load(home).unwrap_or_default()
}

/// Like [`load`], but a file that exists and is not valid JSON is an error with the reason (a
/// reload keeps the last valid config then). A missing file is the default.
pub fn try_load(home: Option<&Path>) -> Result<Config, String> {
    let Some(home) = home else {
        return Ok(Config::default());
    };
    let root = match std::fs::read_to_string(poimen_core::settings::config_path(home)) {
        Ok(text) => poimen_core::jsonc::from_str::<Value>(&text)
            .map_err(|e| format!("config.json is not valid JSON ({e}); keeping the last config"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(e) => {
            return Err(format!(
                "config.json cannot be read ({e}); keeping the last config"
            ));
        }
    };
    let schemes = poimen_core::schemes::load(home);
    Ok(parse(&root, &schemes.schemes))
}

/// Watches the config directory (`config.json` and `themes/`) and calls `changed` on every
/// write, create, rename or removal. The watcher stops when the value is dropped; `None` when
/// the directory does not exist or cannot be watched.
pub fn watch(
    home: &Path,
    changed: impl Fn() + Send + 'static,
) -> Option<notify::RecommendedWatcher> {
    use notify::{EventKind, RecursiveMode, Watcher};
    let dir = poimen_core::settings::config_dir(home);
    let mut watcher = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        if e.is_ok_and(|e| !matches!(e.kind, EventKind::Access(_))) {
            changed();
        }
    })
    .ok()?;
    watcher.watch(&dir, RecursiveMode::Recursive).ok()?;
    Some(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;
    use serde_json::json;

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: mods,
            kind: KeyEventKind::Press,
            state: crossterm::event::KeyEventState::NONE,
        }
    }

    #[test]
    fn key_specs_parse_in_every_spelling() {
        assert_eq!(KeySpec::parse("C-b"), Ok(KeySpec::ctrl('b')));
        assert_eq!(KeySpec::parse("Ctrl+B"), Ok(KeySpec::ctrl('b')));
        assert_eq!(KeySpec::parse("control-a"), Ok(KeySpec::ctrl('a')));
        assert_eq!(
            KeySpec::parse("M-x"),
            Ok(KeySpec {
                code: KeyCode::Char('x'),
                mods: KeyModifiers::ALT
            })
        );
        assert_eq!(KeySpec::parse("d"), Ok(KeySpec::plain(KeyCode::Char('d'))));
        assert_eq!(KeySpec::parse("up"), Ok(KeySpec::plain(KeyCode::Up)));
        assert_eq!(KeySpec::parse("C--"), Ok(KeySpec::ctrl('-')));
        assert_eq!(KeySpec::parse("-"), Ok(KeySpec::plain(KeyCode::Char('-'))));
        assert_eq!(
            KeySpec::parse("S-tab"),
            Ok(KeySpec {
                code: KeyCode::Tab,
                mods: KeyModifiers::SHIFT
            })
        );
    }

    #[test]
    fn non_ascii_keys_parse_without_panicking() {
        assert_eq!(KeySpec::parse("é"), Ok(KeySpec::plain(KeyCode::Char('é'))));
        assert_eq!(KeySpec::parse("C-é"), Ok(KeySpec::ctrl('é')));
        assert_eq!(KeySpec::parse("Ctrl+é"), Ok(KeySpec::ctrl('é')));
        assert_eq!(
            KeySpec::parse("M-ü"),
            Ok(KeySpec {
                code: KeyCode::Char('ü'),
                mods: KeyModifiers::ALT
            })
        );
        assert_eq!(KeySpec::parse("C-+"), Ok(KeySpec::ctrl('+')));
        assert_eq!(KeySpec::parse("Ctrl++"), Ok(KeySpec::ctrl('+')));
        assert_eq!(KeySpec::parse("+"), Ok(KeySpec::plain(KeyCode::Char('+'))));
        assert!(KeySpec::parse("C-éé").unwrap_err().contains("unknown key"));
        assert!(KeySpec::parse("é+").unwrap_err().contains("unknown key"));
        assert!(KeySpec::parse("Hyper-é").unwrap_err().contains("modifier"));
    }

    #[test]
    fn non_ascii_console_entries_parse_or_warn() {
        let c = parse(
            &json!({"console": {"prefix": "C-é", "keys": {"detach": "ü"}}}),
            &[],
        );
        assert_eq!(c.prefix, KeySpec::ctrl('é'));
        assert_eq!(c.keys.detach, KeySpec::plain(KeyCode::Char('ü')));
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);

        let bad = parse(
            &json!({"console": {"prefix": "é-é", "keys": {"detach": "C-éé"}}}),
            &[],
        );
        assert_eq!(bad.prefix, DEFAULT_PREFIX);
        assert_eq!(bad.keys, Keys::default());
        assert_eq!(bad.warnings.len(), 2, "{:?}", bad.warnings);
    }

    #[test]
    fn bad_key_specs_are_errors() {
        assert!(KeySpec::parse("").is_err());
        assert!(KeySpec::parse("Hyper-b").unwrap_err().contains("modifier"));
        assert!(KeySpec::parse("C-bb").unwrap_err().contains("unknown key"));
    }

    #[test]
    fn matching_ignores_shift_on_characters_and_case_with_ctrl() {
        let k = KeySpec::ctrl('b');
        assert!(k.matches(&key(KeyCode::Char('b'), KeyModifiers::CONTROL)));
        assert!(k.matches(&key(
            KeyCode::Char('B'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT
        )));
        assert!(!k.matches(&key(KeyCode::Char('b'), KeyModifiers::NONE)));
        let d = KeySpec::plain(KeyCode::Char('D'));
        assert!(d.matches(&key(KeyCode::Char('D'), KeyModifiers::SHIFT)));
        assert!(!d.matches(&key(KeyCode::Char('d'), KeyModifiers::NONE)));
        let up = KeySpec::plain(KeyCode::Up);
        assert!(!up.matches(&key(KeyCode::Up, KeyModifiers::SHIFT)));
    }

    #[test]
    fn ctrl_byte_and_label() {
        assert_eq!(KeySpec::ctrl('b').ctrl_byte(), Some(0x02));
        assert_eq!(KeySpec::ctrl('a').ctrl_byte(), Some(0x01));
        assert_eq!(KeySpec::plain(KeyCode::Char('b')).ctrl_byte(), None);
        assert_eq!(KeySpec::ctrl('b').label(), "C-b");
        assert_eq!(KeySpec::plain(KeyCode::Down).label(), "↓");
    }

    #[test]
    fn defaults_without_a_config() {
        let c = parse(&json!({}), &[]);
        assert_eq!(c.prefix, DEFAULT_PREFIX);
        assert_eq!(c.keys, Keys::default());
        assert_eq!(c.scheme, None);
        assert!(c.warnings.is_empty());
    }

    #[test]
    fn tab_and_split_keys_default_and_can_be_changed() {
        let d = Keys::default();
        assert_eq!(d.new_tab, KeySpec::plain(KeyCode::Char('c')));
        assert_eq!(d.split_right, KeySpec::plain(KeyCode::Char('%')));
        assert_eq!(d.split_down, KeySpec::plain(KeyCode::Char('"')));
        assert_eq!(d.resize_left, KeySpec::plain(KeyCode::Char('H')));
        // The defaults never share a key, or the config would warn for nothing.
        let all = d.all();
        assert_eq!(all.len(), KEY_ACTIONS.len());
        for (i, k) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(k), "{k:?} is bound twice");
        }
        let c = parse(
            &json!({"console": {"keys": {"new_tab": "t", "close_pane": "q"}}}),
            &[],
        );
        assert_eq!(c.keys.new_tab, KeySpec::plain(KeyCode::Char('t')));
        assert_eq!(c.keys.close_pane, KeySpec::plain(KeyCode::Char('q')));
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        // A key an earlier action already has is a clash.
        let clash = parse(&json!({"console": {"keys": {"new_tab": "x"}}}), &[]);
        assert_eq!(clash.keys, Keys::default());
        assert_eq!(clash.warnings.len(), 1);
    }

    #[test]
    fn console_prefix_and_keys_are_read() {
        let c = parse(
            &json!({"console": {"prefix": "C-a", "keys": {"detach": "q", "next": "w"}}}),
            &[],
        );
        assert_eq!(c.prefix, KeySpec::ctrl('a'));
        assert_eq!(c.keys.detach, KeySpec::plain(KeyCode::Char('q')));
        assert_eq!(c.keys.next, KeySpec::plain(KeyCode::Char('w')));
        assert_eq!(c.keys.previous, KeySpec::plain(KeyCode::Up));
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    }

    #[test]
    fn invalid_console_entries_warn_and_keep_defaults() {
        let c = parse(
            &json!({"console": {"prefix": "Hyper-x", "keys": {"fly": "f", "detach": 3}}}),
            &[],
        );
        assert_eq!(c.prefix, DEFAULT_PREFIX);
        assert_eq!(c.keys, Keys::default());
        assert_eq!(c.warnings.len(), 3, "{:?}", c.warnings);

        let clash = parse(&json!({"console": {"keys": {"detach": "b"}}}), &[]);
        assert_eq!(clash.keys, Keys::default());
        assert!(clash.warnings[0].contains("share a key"));

        let on_prefix = parse(&json!({"console": {"keys": {"detach": "C-b"}}}), &[]);
        assert_eq!(on_prefix.keys, Keys::default());

        let not_object = parse(&json!({"console": 1}), &[]);
        assert_eq!(not_object.warnings, ["console must be an object"]);
    }

    fn scheme(name: &str) -> Scheme {
        let text = format!(
            "[colors]\nforeground = \"#ffffff\"\nbackground = \"#000000\"\n\
             ansi = [\"#000000\", \"#111111\", \"#222222\", \"#333333\", \"#444444\", \"#555555\", \"#666666\", \"#777777\"]\n\
             brights = [\"#888888\", \"#999999\", \"#aaaaaa\", \"#bbbbbb\", \"#cccccc\", \"#dddddd\", \"#eeeeee\", \"#ffffff\"]\n\
             [metadata]\nname = \"{name}\"\n"
        );
        poimen_core::schemes::parse_scheme(&text, "x").unwrap()
    }

    #[test]
    fn color_schema_picks_a_user_scheme_or_none() {
        let schemes = [scheme("mine"), scheme("day")];
        let named = parse(&json!({"colorSchema": "mine"}), &schemes);
        assert_eq!(named.scheme.map(|s| s.name).as_deref(), Some("mine"));
        let pair = json!({"colorSchema": {"light": "day", "dark": "mine"}, "theme": "light"});
        assert_eq!(
            parse(&pair, &schemes).scheme.map(|s| s.name).as_deref(),
            Some("day")
        );
        let dark = json!({"colorSchema": {"light": "day", "dark": "mine"}});
        assert_eq!(
            parse(&dark, &schemes).scheme.map(|s| s.name).as_deref(),
            Some("mine")
        );
        // A bundled scheme of the app (not a user file) leaves the terminal's own colors.
        assert_eq!(
            parse(&json!({"colorSchema": "poimen"}), &schemes).scheme,
            None
        );
    }

    #[test]
    fn sidebar_rows_come_from_the_shared_parser() {
        let c = parse(
            &json!({"sidebar": {"rows": {"terminal": [["name", "$cost"]]}}}),
            &[],
        );
        let lines = c.rows.terminal.unwrap();
        assert_eq!(lines[0][1].token, "$cost");
        assert!(c.rows.workspace.is_none());
    }

    #[test]
    fn group_worktrees_defaults_on_and_the_setting_turns_it_off() {
        assert!(parse(&json!({}), &[]).group_worktrees);
        let c = parse(&json!({"sidebar": {"groupWorktrees": false}}), &[]);
        assert!(!c.group_worktrees);
        let c = parse(&json!({"sidebar": {"groupWorktrees": "no"}}), &[]);
        assert!(c.group_worktrees && c.warnings[0].contains("groupWorktrees"));
    }

    #[test]
    fn sidebar_sort_comes_from_the_shared_parser() {
        assert_eq!(parse(&json!({}), &[]).sort, SidebarSort::Manual);
        let c = parse(&json!({"sidebar": {"sort": "name"}}), &[]);
        assert_eq!(c.sort, SidebarSort::Name);
        let c = parse(&json!({"sidebar": {"sort": "attention"}}), &[]);
        assert_eq!(c.sort, SidebarSort::Attention);
        let c = parse(&json!({"sidebar": {"sort": "recent"}}), &[]);
        assert_eq!(c.sort, SidebarSort::Recent);
        let c = parse(&json!({"sidebar": {"sort": "newest"}}), &[]);
        assert_eq!(c.sort, SidebarSort::Manual);
        assert_eq!(c.warnings.len(), 1);
    }

    #[test]
    fn a_leftover_notifications_key_is_ignored_and_the_list_key_stays() {
        // The console sends no system notification and ignores the `notifications` key of the app.
        let c = parse(
            &json!({"notifications": {"done": false, "blocked": "no"}}),
            &[],
        );
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        assert_eq!(c, parse(&json!({}), &[]));
        let c = parse(&json!({"console": {"keys": {"notifications": "i"}}}), &[]);
        assert_eq!(c.keys.notifications, KeySpec::plain(KeyCode::Char('i')));
    }

    #[test]
    fn load_without_home_or_file_is_the_default() {
        assert_eq!(load(None), Config::default());
        let c = load(Some(Path::new("/nonexistent/poimen-home")));
        assert_eq!(c, Config::default());
    }
}
