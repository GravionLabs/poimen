//! `poimen devices` against an in-process poimen-server on a temporary socket; the phone's side
//! of the pairing runs over a socket pair, as the relay would give it. Unix-only, as the other
//! tests with a server.
#![cfg(unix)]

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use server_dir::ServerDir;
use std::io::{self, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use poimen_client::Client;
use poimen_console::cli::DevicesCommand;
use poimen_console::commands::Failure;
use poimen_console::devices;
use poimen_link::{PairingOffer, StaticKey, pair_as_device};
use poimen_server::{Config, DeviceLink, PtyHost, Server};

struct Fixture {
    dir: ServerDir,
    client: Client,
    link: DeviceLink,
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-devices-{name}-"));
    let state_file = dir.join("state").join("server.json");
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        history_dir: state_file.with_file_name("history"),
        state_file,
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let server = Server::bind(config.clone()).unwrap();
    let link = server.devices();
    dir.serve(server);
    Fixture {
        client: Client::new(&config.socket),
        link,
        dir,
    }
}

/// The console's output; a phone "scans" the offer URI as soon as it is printed.
struct Screen {
    text: Vec<u8>,
    link: DeviceLink,
    scanned: bool,
}

impl Write for Screen {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.text.extend_from_slice(buf);
        Ok(buf.len())
    }

    // `pair` flushes once the offer is out, before it waits for the device.
    fn flush(&mut self) -> io::Result<()> {
        if self.scanned {
            return Ok(());
        }
        self.scanned = true;
        let text = String::from_utf8_lossy(&self.text);
        let uri = text
            .lines()
            .find(|l| l.starts_with("poimen-pair:"))
            .expect("no URI was printed");
        let offer = PairingOffer::parse(uri).unwrap();
        let (device_end, server_end) = UnixStream::pair()?;
        let link = self.link.clone();
        let server = thread::spawn(move || link.accept_pairing(&mut &server_end).map(|_| ()));
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let key = StaticKey::generate().unwrap();
        pair_as_device(
            &mut &device_end,
            &offer,
            &key,
            "Pixel 9",
            now.as_millis() as u64,
        )
        .unwrap();
        server.join().unwrap().unwrap();
        Ok(())
    }
}

impl Fixture {
    fn pair(&self, typed: &str) -> (Result<(), Failure>, String) {
        let mut screen = Screen {
            text: Vec::new(),
            link: self.link.clone(),
            scanned: false,
        };
        let command = DevicesCommand::Pair {
            relay: Some("wss://relay.example".into()),
        };
        let result = devices::run(
            &self.client,
            None,
            &command,
            true,
            &mut BufReader::new(typed.as_bytes()),
            &mut screen,
        );
        (result, String::from_utf8(screen.text).unwrap())
    }

    fn run(&self, command: DevicesCommand) -> Result<String, String> {
        let mut out = Vec::new();
        devices::run(
            &self.client,
            Some(self.dir.join("home").as_path()),
            &command,
            true,
            &mut io::empty(),
            &mut out,
        )
        .map_err(|Failure(m)| m)?;
        Ok(String::from_utf8(out).unwrap())
    }

    fn list(&self) -> String {
        self.run(DevicesCommand::List { json: false }).unwrap()
    }
}

#[test]
fn typing_y_pairs_the_device() {
    let f = fixture("accept");
    let (result, text) = f.pair("y\n");
    result.unwrap();
    assert!(text.contains("Device:     Pixel 9"), "{text}");
    assert!(text.contains("Check code: "), "{text}");
    assert!(text.contains("paired Pixel 9 (dev-"), "{text}");
    assert!(f.list().contains("Pixel 9"));
}

#[test]
fn any_other_answer_rejects_the_device() {
    for (i, typed) in ["", "\n", "n\n", "yes please\n"].into_iter().enumerate() {
        let f = fixture(&format!("reject{i}"));
        let (result, _) = f.pair(typed);
        let Failure(message) = result.unwrap_err();
        assert!(message.contains("rejected"), "{typed:?}: {message}");
        assert!(f.list().contains("no paired devices"), "{typed:?}");
    }
}

#[test]
fn pairing_without_a_terminal_is_refused_before_an_offer_exists() {
    let f = fixture("no-terminal");
    let command = DevicesCommand::Pair {
        relay: Some("wss://relay.example".into()),
    };
    let mut screen = Screen {
        text: Vec::new(),
        link: f.link.clone(),
        scanned: false,
    };
    let mut input = BufReader::new(&b"y\n"[..]);
    let result = devices::run(&f.client, None, &command, false, &mut input, &mut screen);
    let Failure(message) = result.unwrap_err();
    assert!(message.contains("needs a terminal"), "{message}");
    assert!(message.contains("ssh -t"), "{message}");
    assert!(screen.text.is_empty() && !screen.scanned);
    assert!(f.list().contains("no paired devices"));
}

#[test]
fn approvals_and_revoke_take_a_name() {
    let f = fixture("revoke");
    f.pair("y\n").0.unwrap();
    assert!(f.list().contains("approvals off"));
    f.run(DevicesCommand::Approvals {
        device: "Pixel 9".into(),
        allow: true,
    })
    .unwrap();
    assert!(f.list().contains("approvals on"));
    f.run(DevicesCommand::Revoke {
        device: "Pixel 9".into(),
    })
    .unwrap();
    assert!(f.list().contains("no paired devices"));
}

#[test]
fn an_id_wins_and_a_shared_name_is_refused() {
    let f = fixture("ambiguous");
    let add = || {
        f.link
            .pair("phone", StaticKey::generate().unwrap().public())
            .unwrap()
            .id
    };
    let (first, second) = (add(), add());
    let message = f
        .run(DevicesCommand::Revoke {
            device: "phone".into(),
        })
        .unwrap_err();
    assert!(
        message.contains(&first) && message.contains(&second),
        "{message}"
    );
    f.run(DevicesCommand::Revoke {
        device: first.clone(),
    })
    .unwrap();
    let left = f.list();
    assert!(!left.contains(&first) && left.contains(&second), "{left}");
}

#[test]
fn revoking_an_unknown_name_fails_with_a_message() {
    let f = fixture("unknown");
    let message = f
        .run(DevicesCommand::Revoke {
            device: "nobody".into(),
        })
        .unwrap_err();
    assert!(message.contains("no paired device \"nobody\""), "{message}");
}

#[test]
fn pairing_without_a_relay_says_where_to_set_one() {
    let f = fixture("no-relay");
    let message = f.run(DevicesCommand::Pair { relay: None }).unwrap_err();
    assert!(message.contains("relay.url"), "{message}");
}
