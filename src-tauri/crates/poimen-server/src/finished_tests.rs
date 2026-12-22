use super::*;

fn record() -> Record {
    Record {
        id: "w1".into(),
        path: "/r/.worktrees/x".into(),
        branch: Some("x".into()),
        start: "abc".into(),
        pushed: Some("def".into()),
        spaces: vec!["s2".into()],
        workers: vec![Worker {
            terminal: "t1".into(),
            reported: false,
            done_since: None,
        }],
        user_opened: false,
        torn_down: true,
        teardown_failed: None,
    }
}

#[test]
fn the_records_survive_a_restart_and_a_broken_file_forgets_them() {
    let dir = tempfile::tempdir().unwrap();
    let state_file = dir.path().join("server.json");
    let finished = Finished::load(&state_file);
    lock(&finished.state).records.push(record());
    finished.save(&lock(&finished.state)).unwrap();
    let again = Finished::load(&state_file);
    assert_eq!(lock(&again.state).records, vec![record()]);
    std::fs::write(dir.path().join(FILE), "{ half").unwrap();
    assert!(lock(&Finished::load(&state_file).state).records.is_empty());
}

#[test]
fn done_stays_when_the_agent_ends_and_is_dropped_by_new_work() {
    let mut state = State {
        records: vec![record()],
        ..State::default()
    };
    assert!(note_status(&mut state, "t1", AgentStatus::Done, 5));
    assert!(!note_status(&mut state, "t1", AgentStatus::Done, 9));
    assert!(!note_status(&mut state, "t1", AgentStatus::Gone, 9));
    assert_eq!(state.records[0].workers[0].done_since, Some(5));
    assert!(note_status(&mut state, "t1", AgentStatus::Working, 10));
    assert_eq!(state.records[0].workers[0].done_since, None);
    assert!(!state.records[0].torn_down, "new work is torn down again");
    assert!(!note_status(&mut state, "t9", AgentStatus::Done, 11));
}

#[test]
fn what_a_terminal_sends_by_itself_is_not_typing() {
    for sent in ["\u{1b}[I", "\u{1b}[O", "\u{1b}[<0;1;1M", "\u{1b}[?62c"] {
        assert!(!is_typed(sent), "{sent:?}");
    }
    for typed in ["a", "\r", "\u{3}", "\u{1b}[200~text\u{1b}[201~"] {
        assert!(is_typed(typed), "{typed:?}");
    }
}

/// Workers in a linked worktree of a real repository whose git can be made to hang.
#[cfg(unix)]
mod slow_git {
    use std::fs::File;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use poimen_client::Client;
    use poimen_protocol::{TerminalCreate, WorkerWorktree};
    use serde_json::json;

    use super::super::Record;
    use crate::test_dir::server_dir::ServerDir;
    use crate::test_dir::within_deadline;
    use crate::{Config, PtyHost, Server, Shared, lock, now_millis};

    struct Env {
        client: Client,
        shared: Arc<Shared>,
        space: String,
        worktree: PathBuf,
        dir: ServerDir,
    }

    fn run(program: &str, dir: &Path, args: &[&str]) {
        let status = poimen_core::gui_path::command(program)
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap();
        assert!(status.success(), "{program} {args:?}");
    }

    fn start(name: &str) -> Env {
        let dir = ServerDir::new(&format!("fi-{name}-"));
        let repo = dir.join("repo");
        std::fs::create_dir(&repo).unwrap();
        run("git", &repo, &["init", "-q", "-b", "main"]);
        let author = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "init"];
        run("git", &repo, &[&author[..], &commit[..]].concat());
        run("git", &repo, &["worktree", "add", "-q", "-b", "x", "../wt"]);
        let config = Config {
            socket: dir.join("run").join("server.sock"),
            state_file: dir.join("state").join("server.json"),
            history_dir: dir.join("state").join("history"),
            scrollback: 1000,
            home: None,
            pty_host: PtyHost::launch(poimen_pty_host::spawn_in_thread),
        };
        let server = Server::bind(config.clone()).unwrap();
        let shared = Arc::clone(&server.shared);
        dir.serve(server);
        let client = Client::new(&config.socket);
        let space = client
            .create_space("s", &repo.display().to_string())
            .unwrap()
            .id;
        Env {
            client,
            shared,
            space,
            worktree: dir.join("wt"),
            dir,
        }
    }

    impl Env {
        /// Starts `script` in a terminal, as a worker in the worktree with `created`.
        fn terminal(&self, script: &str, created: Option<bool>) -> String {
            self.client
                .create_terminal(&TerminalCreate {
                    space_id: self.space.clone(),
                    command: Some(vec!["sh".into(), "-c".into(), script.into()]),
                    worker_worktree: created.map(|created| WorkerWorktree {
                        path: self.worktree.display().to_string(),
                        created,
                        new_space: false,
                    }),
                    ..Default::default()
                })
                .unwrap()
                .id
        }

        /// From now on every git in the worktree, and only there, waits for its config, a pipe
        /// nobody writes.
        fn block_git(&self) -> PathBuf {
            let pipe = self.dir.join("pipe");
            run("mkfifo", &self.dir, &["pipe"]);
            let include = pipe.display().to_string();
            let per_worktree = ["config", "extensions.worktreeConfig", "true"];
            run("git", &self.worktree, &per_worktree);
            let args = ["config", "--worktree", "include.path", &include];
            run("git", &self.worktree, &args);
            pipe
        }

        /// Every git answers again, also one that waits now.
        fn release_git(&self) {
            let pipe = self.dir.join("pipe");
            // Held for writing, so that a git just opening the pipe gets its end too.
            let Ok(held) = File::options().read(true).write(true).open(&pipe) else {
                return;
            };
            let empty = self.dir.join("empty");
            let _ = File::create(&empty).and_then(|_| std::fs::rename(&empty, &pipe));
            drop(held);
        }

        fn records(&self) -> Vec<Record> {
            lock(&self.shared.finished.state).records.clone()
        }
    }

    /// The server's own sweeper outlives the test: it must leave no git waiting and find no record
    /// to log about, which would bring the removed directory back.
    impl Drop for Env {
        fn drop(&mut self) {
            self.release_git();
            let _swept = lock(&self.shared.finished.sweeping);
            lock(&self.shared.finished.state).records.clear();
        }
    }

    fn workers(record: &Record) -> Vec<&str> {
        record.workers.iter().map(|w| w.terminal.as_str()).collect()
    }

    #[test]
    fn input_to_another_terminal_arrives_while_git_blocks_for_a_new_worker() {
        let env = start("input");
        let got = env.dir.join("got");
        let script = format!("read line; echo \"$line\" > '{}'; read more", got.display());
        let other = env.terminal(&script, None);
        let pipe = env.block_git();
        thread::scope(|scope| {
            let starting = scope.spawn(|| env.terminal("sleep 600", Some(true)));
            // Opens once a git reads the pipe, which then waits for its end.
            let at = pipe.clone();
            let writer = within_deadline(move || File::options().write(true).open(at).unwrap());
            let client = env.client.clone();
            within_deadline(move || {
                let report = json!({"terminal_id": other, "seq": 1, "status": "working"});
                client.request("terminal.report_agent", report).unwrap();
                client.input(&other, "hello\n").unwrap();
                let end = Instant::now() + Duration::from_secs(20);
                while std::fs::read_to_string(&got).unwrap_or_default() != "hello\n" {
                    assert!(Instant::now() < end, "the input did not arrive");
                    thread::yield_now();
                }
            });
            assert!(!starting.is_finished(), "git did not block the start");
            // Git answers again: the worktree gets its record.
            env.release_git();
            drop(writer);
            let worker = starting.join().unwrap();
            let records = env.records();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].branch.as_deref(), Some("x"));
            assert_eq!(workers(&records[0]), [worker]);
        });
    }

    #[test]
    fn a_git_that_never_answers_ends_the_wait_and_keeps_the_record() {
        let env = start("hang");
        let first = env.terminal("sleep 600", Some(true));
        env.block_git();
        let second = env.terminal("sleep 600", Some(false));
        env.shared.finished_sweep(now_millis());
        let records = env.records();
        assert_eq!(records.len(), 1, "the record is not forgotten");
        assert_eq!(workers(&records[0]), [first, second]);
    }
}
