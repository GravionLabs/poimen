//! A process of a test gets neither the live server's variables nor the user's home, also when the
//! run inherited them.

#![cfg(unix)]

use std::process::Command;

use poimen_client::Client;
use poimen_client::protocol::TerminalCreate;
use poimen_server::{Config, Server};

use crate::server_dir::ServerDir;

const CHILD: &str = "POIMEN_ISOLATION_TEST_CHILD";
const TEST: &str = "isolation::no_process_of_a_test_gets_the_live_variables_or_the_users_home";
/// Prints what a process got: the inherited variable and the home directory.
const PRINT: &str = r#"printf 'issue=[%s] home=%s;' "${POIMEN_ISSUE:-}" "$HOME""#;

#[test]
fn no_process_of_a_test_gets_the_live_variables_or_the_users_home() {
    if std::env::var_os(CHILD).is_none() {
        // The crate forbids `unsafe` (`set_var`), so the test runs itself again with a variable
        // of a live server in its environment.
        #[allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--test-threads=1"])
            .env(CHILD, "1")
            .env("POIMEN_ISSUE", "live")
            .status()
            .unwrap();
        assert!(status.success(), "the child run failed: {status}");
        return;
    }
    let dir = ServerDir::new("poimen-isolation-");
    let home = dir.display().to_string();

    let out = crate::test_env::command("sh", &dir)
        .args(["-c", PRINT])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("issue=[] home={home};")
    );

    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::server_dir::pty_host(&dir),
    };
    dir.serve(Server::bind(config.clone()).unwrap());
    let client = Client::new(&config.socket);
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let space = client
        .create_space("api", &dir.join("work").display().to_string())
        .unwrap();
    let out = dir.join("got");
    client
        .create_terminal(&TerminalCreate {
            space_id: space.id,
            command: Some(vec![
                "sh".into(),
                "-c".into(),
                format!("{PRINT} > {0}.tmp && mv {0}.tmp {0}", out.display()),
            ]),
            ..Default::default()
        })
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let got = loop {
        if let Ok(got) = std::fs::read_to_string(&out) {
            break got;
        }
        assert!(std::time::Instant::now() < deadline, "no output");
        std::thread::yield_now();
    };
    assert_eq!(got, format!("issue=[] home={home};"));
}
