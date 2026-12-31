//! Text a program copies with OSC 52 goes on to the terminal the TUI runs in (#2798), against an
//! in-process server. Unix-only: the program is a POSIX shell script.
#![cfg(unix)]

use crate::server_dir::ServerDir;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossterm::event::{Event as InputEvent, KeyCode, KeyEvent, KeyModifiers};
use poimen_client::Client;
use poimen_client::protocol::{AttachMode, TerminalCreate, decode_bytes};
use poimen_console::session::Error;
use poimen_console::tui::{self, Options, Outcome};
use poimen_server::Server;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

/// Copies `old` on its start, then every line it reads (as base64), and says when it did.
const PROGRAM: &str = r#"copy() { printf '\033]52;c;%s\a' "$1"; echo "sent-$1"; }
copy b2xk; while read -r text; do copy "$text"; done"#;

fn wait_until(what: &str, mut pred: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !pred() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        thread::yield_now();
    }
}

/// A server with one terminal whose program has copied `old` already.
fn terminal_that_copied(dir: &ServerDir) -> (Client, String) {
    let config = dir.config();
    dir.serve(Server::bind(config.clone()).unwrap());
    let client = Client::new(&config.socket);
    let space = client
        .create_space("work", &dir.display().to_string())
        .unwrap()
        .id;
    let id = client
        .create_terminal(&TerminalCreate {
            space_id: space,
            command: Some(["sh", "-c", PROGRAM].map(String::from).to_vec()),
            ..Default::default()
        })
        .unwrap()
        .id;
    wait_until("the program copied", || {
        let seen = client.attach(&id, AttachMode::Observe, false).unwrap();
        let screen = decode_bytes(&seen.info.snapshot).unwrap();
        String::from_utf8_lossy(&screen).contains("sent-b2xk")
    });
    (client, id)
}

struct Running {
    input: Sender<InputEvent>,
    screen: Arc<Mutex<Buffer>>,
    /// What the TUI wrote to its own terminal besides the frames.
    outer: Arc<Mutex<Vec<u8>>>,
    handle: JoinHandle<Result<Outcome, Error>>,
}

fn start(client: &Client) -> Running {
    let (input, rx) = mpsc::channel();
    let screen = Arc::new(Mutex::new(Buffer::empty(Default::default())));
    let outer = Arc::new(Mutex::new(Vec::new()));
    let client = Client::new(client.socket());
    let opts = Options {
        outer: outer.clone(),
        ..crate::common::tui_options(&screen)
    };
    let handle = thread::spawn(move || {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        tui::run(&client, &opts, rx, &mut terminal, &AtomicBool::new(false))
    });
    Running {
        input,
        screen,
        outer,
        handle,
    }
}

impl Running {
    fn wait_for(&self, needle: &str) {
        wait_until(needle, || {
            crate::common::screen_text(&self.screen).contains(needle)
        });
    }

    fn key(&self, code: KeyCode, mods: KeyModifiers) {
        let key = KeyEvent::new(code, mods);
        self.input.send(InputEvent::Key(key)).unwrap();
    }

    fn outer(&self) -> String {
        String::from_utf8(self.outer.lock().unwrap().clone()).unwrap()
    }

    fn detach(self) {
        self.key(KeyCode::Char('b'), KeyModifiers::CONTROL);
        self.key(KeyCode::Char('d'), KeyModifiers::NONE);
        let outcome = crate::common::join_within(self.handle, &self.screen).unwrap();
        assert_eq!(outcome, Outcome::Detached);
    }
}

#[test]
fn the_focused_pane_copies_new_text_and_nothing_of_the_snapshot() {
    let dir = ServerDir::new("poimen-tui-copy-");
    let (client, _) = terminal_that_copied(&dir);
    let t = start(&client);
    t.wait_for("sent-b2xk");
    for c in "aGVsbG8gw7w=".chars() {
        t.key(KeyCode::Char(c), KeyModifiers::NONE);
    }
    t.key(KeyCode::Enter, KeyModifiers::NONE);
    t.wait_for("sent-aGVsbG8gw7w=");
    assert_eq!(t.outer(), "\x1b]52;c;aGVsbG8gw7w=\x07");
    t.detach();
}

#[test]
fn an_observed_pane_copies_nothing() {
    let dir = ServerDir::new("poimen-tui-copy-observed-");
    let (client, id) = terminal_that_copied(&dir);
    let other = client.attach(&id, AttachMode::Control, false).unwrap();
    let t = start(&client);
    t.wait_for("observing");
    other.writer().unwrap().input("aGVsbG8=\n").unwrap();
    t.wait_for("sent-aGVsbG8=");
    assert_eq!(t.outer(), "");
    t.detach();
}
