//! `Server::bind_with`: what the test gives is used from the first request on, so no request meets
//! the real clock or the real `gh`.

use std::io;
use std::sync::{Arc, Mutex};

use poimen_client::protocol::{ErrorCode, ScheduleList};
use poimen_client::{Client, ClientError};
use poimen_core::github::Output;
use poimen_core::repos::Gh;
use poimen_core::settings;
use poimen_server::{Config, Dependencies, Server};
use serde_json::json;

use crate::server_dir::ServerDir;

/// 2026-01-10 08:59 UTC.
const BEFORE_NINE: u64 = 1_768_035_540_000;

/// Refuses every call and records it.
#[derive(Default)]
struct RefusingGh(Mutex<Vec<Vec<String>>>);

impl Gh for RefusingGh {
    fn run(&self, args: &[String]) -> io::Result<Output> {
        self.0.lock().unwrap().push(args.to_vec());
        Ok(Output {
            code: Some(1),
            stdout: String::new(),
            stderr: "refused by the fake".into(),
        })
    }
}

#[test]
fn the_given_clock_and_gh_answer_the_first_requests() {
    let dir = ServerDir::new("poimen-deps-");
    let home = dir.join("home");
    std::fs::create_dir_all(settings::config_dir(&home)).unwrap();
    let user = json!({
        "tasks": {"modes": [{"name": "job", "command": ["true"], "worktree": false}]},
        "schedules": [{"cron": "0 9 * * *", "timezone": "UTC",
                       "dir": dir.display().to_string(), "mode": "job"}],
        "reposDir": dir.join("src").join("{owner}").join("{repo}"),
    });
    std::fs::write(settings::config_path(&home), user.to_string()).unwrap();
    let config = Config {
        home: Some(home),
        ..dir.config()
    };
    let gh = Arc::new(RefusingGh::default());
    let dependencies = Dependencies {
        clock: Arc::new(|| BEFORE_NINE),
        gh: gh.clone(),
        ..Dependencies::default()
    };
    dir.serve(Server::bind_with(config.clone(), dependencies).unwrap());
    let client = Client::new(&config.socket);

    let list = client.request("schedule.list", json!({})).unwrap();
    let list: ScheduleList = serde_json::from_value(list).unwrap();
    // 09:00 of the fake day.
    assert_eq!(list.schedules[0].next_ms, Some(1_768_035_600_000));

    let refused = client.request("repo.ensure", json!({"owner": "acme", "repo": "api"}));
    let Err(ClientError::Server { code, message }) = refused else {
        panic!("the fake gh was not asked: {refused:?}");
    };
    assert_eq!(code, ErrorCode::Internal);
    assert!(message.contains("refused by the fake"), "{message}");
    let calls = gh.0.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][..3], ["repo", "clone", "acme/api"]);
}
