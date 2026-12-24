//! What poimen types into a shell from a title, a branch or a prompt stays one command (a real
//! interactive shell on a PTY). Unix-only.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

#[path = "../../../test-support/server_dir.rs"]
mod server_dir;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use poimen_client::Client;
use poimen_client::protocol::TerminalCreate;
use poimen_core::tasks::{Cmd, CommandSpec, TaskVars, expand_command};
use poimen_core::typed_line::Shell;
use poimen_server::{Config, PtyHost, Server};
use server_dir::ServerDir;

const WAIT: Duration = Duration::from_secs(20);

/// The lines a task types for `value` as its title, branch and prompt.
fn lines(value: &str) -> Vec<String> {
    let vars = TaskVars {
        branch: value.into(),
        prompt: value.into(),
        ..TaskVars::new(7, value, "https://x/7", "r")
    };
    let mut lines: Vec<String> = ["{title}", "{branch}", "{prompt}"]
        .map(|v| CommandSpec::Shell(format!("true {v}")))
        .iter()
        .map(|spec| expand_command(spec, &vars, Shell::Posix).line(Shell::Posix))
        .collect();
    lines.push(Cmd::Argv(vec!["true".into(), value.into()]).line(Shell::Posix));
    lines
}

#[test]
fn a_value_with_keys_or_quotes_types_no_command_of_its_own() {
    let dir = ServerDir::new("poimen-typed-");
    let work = dir.join("work").display().to_string();
    std::fs::create_dir_all(&work).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
    };
    let client = Client::new(&config.socket);
    dir.serve(Server::bind(config).unwrap());
    let space = client.create_space("work", &work).unwrap().id;
    let shells: [&[&str]; 3] = [
        &["bash", "--norc", "--noprofile", "-i"],
        &["zsh", "-f", "-i"],
        &["fish", "--no-config", "-i"],
    ];
    let mut tried = 0;
    for shell in shells {
        let create = TerminalCreate {
            space_id: space.clone(),
            command: Some(shell.iter().map(|&a| a.into()).collect()),
            ..Default::default()
        };
        // Not installed here.
        let Ok(terminal) = client.create_terminal(&create) else {
            continue;
        };
        let file = |name: &str| dir.join("work").join(format!("{name}-{}", shell[0]));
        let run = |line: &str| client.input(&terminal.id, &format!("{line}\r")).unwrap();
        // Written to by the shell, read once it does.
        let ran_so_far = |name: &str| {
            let pipe = file(name);
            assert!(
                Command::new("mkfifo")
                    .arg(&pipe)
                    .status()
                    .unwrap()
                    .success()
            );
            run(&format!("echo ok > {name}-{}", shell[0]));
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || tx.send(std::fs::read(pipe).is_ok()));
            assert_eq!(rx.recv_timeout(WAIT), Ok(true), "{} at {name}", shell[0]);
        };
        // The line editor is on once the shell ran a line.
        ran_so_far("start");
        for before in [
            "x\u{15}",
            "x\u{3}",
            "x\u{1b}\u{15}",
            "x' ; ",
            "x\\' ; ",
            "x\r",
        ] {
            for line in lines(&format!("{before}touch ran-{} #", shell[0])) {
                run(&line);
            }
        }
        ran_so_far("end");
        assert!(!file("ran").exists(), "{}", shell[0]);
        tried += 1;
    }
    assert!(tried > 0, "no shell to try");
}
