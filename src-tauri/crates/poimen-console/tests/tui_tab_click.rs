//! A left click on a tab label of the TUI's tab bar shows that tab (the in-process server of
//! `tui.rs`, drawn on ratatui's test backend). Unix-only: the terminals run POSIX shell scripts.
#![cfg(unix)]

mod common;
#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossterm::event::{
    Event as InputEvent, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use poimen_client::Client;
use poimen_client::protocol::{Tab, TerminalCreate};
use poimen_console::session::Error;
use poimen_console::tui::config::Config;
use poimen_console::tui::{self, Options, Outcome};
use poimen_server::{Config as ServerConfig, PtyHost, Server};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

struct Fixture {
    /// Keeps the socket directory (and the server serving it) alive.
    _dir: ServerDir,
    client: Client,
    space: String,
}

fn fixture() -> Fixture {
    let dir = ServerDir::new("poimen-tui-tab-click-");
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let config = ServerConfig {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    dir.serve(server);
    let client = Client::new(&config.socket);
    let work = dir.join("work").canonicalize().unwrap();
    let space = client
        .create_space("work", &work.display().to_string())
        .unwrap()
        .id;
    Fixture {
        _dir: dir,
        client,
        space,
    }
}

impl Fixture {
    /// A terminal named `name` in its own tab that prints `first-<name>`, then echoes (`cat`).
    fn cat_terminal(&self, name: &str) -> String {
        self.client
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                name: Some(name.into()),
                command: Some(vec![
                    "sh".into(),
                    "-c".into(),
                    format!("printf first-{name}; exec cat"),
                ]),
                ..Default::default()
            })
            .unwrap()
            .id
    }

    fn tab_of(&self, terminal: &str) -> Tab {
        let layout = self.client.list_layout().unwrap();
        layout
            .tabs
            .into_iter()
            .find(|t| t.root.contains_terminal(terminal))
            .unwrap()
    }

    fn active_tab(&self) -> String {
        let layout = self.client.list_layout().unwrap();
        let space = layout.spaces.iter().find(|s| s.id == self.space).unwrap();
        space.active_tab.clone().unwrap()
    }
}

fn wait_until(what: &str, mut pred: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !pred() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

struct Running {
    input: Sender<InputEvent>,
    screen: Arc<Mutex<Buffer>>,
    handle: JoinHandle<Result<Outcome, Error>>,
}

fn start(f: &Fixture) -> Running {
    let (input, rx) = mpsc::channel();
    let screen = Arc::new(Mutex::new(Buffer::empty(Default::default())));
    let stop = Arc::new(AtomicBool::new(false));
    let client = Client::new(f.client.socket());
    let opts = Options {
        config: Config::default(),
        home: None,
        own_terminal: None,
        mirror: Some(screen.clone()),
        issues: None,
    };
    let handle = thread::spawn(move || {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        tui::run(&client, &opts, rx, &mut terminal, &stop)
    });
    Running {
        input,
        screen,
        handle,
    }
}

impl Running {
    fn text(&self) -> String {
        common::screen_text(&self.screen)
    }

    /// The pane's part of the screen (right of the 32-column sidebar, above the status line).
    fn pane_text(&self) -> String {
        let buf = self.screen.lock().unwrap();
        let a = buf.area;
        (a.top()..a.bottom().saturating_sub(1))
            .map(|y| {
                (32..a.right())
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn wait_for(&self, needle: &str) {
        wait_until(needle, || self.text().contains(needle));
    }

    /// A left press at a cell, as the terminal reports it.
    fn click(&self, column: u16, row: u16) {
        self.input
            .send(InputEvent::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            }))
            .unwrap();
    }

    fn detach(self) -> Outcome {
        self.input
            .send(InputEvent::Key(crossterm::event::KeyEvent::new(
                KeyCode::Char('b'),
                KeyModifiers::CONTROL,
            )))
            .unwrap();
        self.input
            .send(InputEvent::Key(crossterm::event::KeyEvent::new(
                KeyCode::Char('d'),
                KeyModifiers::NONE,
            )))
            .unwrap();
        common::join_within(self.handle, &self.screen).unwrap()
    }
}

#[test]
fn a_click_on_a_tab_label_shows_that_tab() {
    let f = fixture();
    f.cat_terminal("one");
    let two = f.cat_terminal("two");
    let t = start(&f);
    t.wait_for("first-one");
    wait_until("tab bar", || {
        t.text()
            .lines()
            .next()
            .is_some_and(|l| l.contains("1:one") && l.contains("2:two"))
    });
    // The bar starts at column 32; " 1:one " is 7 cells, so the label of tab 2 starts at 39.
    t.click(40, 0);
    wait_until("second tab by click", || {
        t.pane_text().contains("first-two")
    });
    wait_until("server focus", || f.tab_of(&two).tab_id == f.active_tab());
    // A click on the focused tab's label and on the empty rest of the bar changes nothing.
    // Input is handled in order, so the detach after the clicks ends the loop only once they are
    // done.
    t.click(40, 0);
    t.click(90, 0);
    assert_eq!(t.detach(), Outcome::Detached);
    assert_eq!(f.tab_of(&two).tab_id, f.active_tab());
}
