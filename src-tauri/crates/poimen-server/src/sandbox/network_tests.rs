use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::thread;

use poimen_core::agent_events::Reducer;
use poimen_core::sandbox_hosts::add_user_host;

use super::*;
use crate::test_dir::TestDir;

struct Fixture {
    dir: TestDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            dir: TestDir::new("sandbox-network"),
        }
    }

    fn start(&self, profile: &str, allowed: &[&str]) -> Network {
        Network::start(NetworkSpec {
            profile: profile.into(),
            allowed: allowed.iter().map(|h| (*h).to_owned()).collect(),
            user_hosts: profile == "worktree",
            cwd: self.dir.to_path_buf(),
            title: "triage".into(),
            home: Some(self.dir.join("home")),
            events_dir: Some(self.dir.join("events")),
            port: 0,
        })
        .unwrap()
    }

    /// The only run file.
    fn run_file(&self) -> String {
        let files: Vec<_> = std::fs::read_dir(self.dir.join("events"))
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        match files.as_slice() {
            [] => String::new(),
            [file] => std::fs::read_to_string(file.path()).unwrap(),
            _ => panic!("more than one run file"),
        }
    }
}

/// A server on a loopback port that answers one connection with what it read first.
fn echo() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            (&stream).write_all(line.as_bytes()).unwrap();
        }
    });
    port
}

/// Sends `request` to the proxy and reads until it closes.
fn send(network: &Network, request: &[u8]) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, network.port())).unwrap();
    stream.write_all(request).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

fn connect_request(host: &str, port: u16, then: &str) -> Vec<u8> {
    format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}\r\n\r\n{then}").into_bytes()
}

#[test]
fn the_decider_answers_for_allowed_denied_and_user_added_hosts() {
    let fixture = Fixture::new();
    let network = fixture.start("worktree", &["api.anthropic.com", "*.example.org"]);
    let decide = |host| network.policy.decide(host, 443);
    assert!(decide("api.anthropic.com"));
    assert!(decide("a.example.org"));
    assert_eq!(fixture.run_file(), "", "an allowed request writes nothing");
    assert!(!decide("git.corp"));
    add_user_host(&fixture.dir.join("home"), "git.corp").unwrap();
    assert!(decide("git.corp"), "the next request, on the same proxy");
}

#[test]
fn the_users_hosts_do_not_apply_to_offline() {
    let fixture = Fixture::new();
    add_user_host(&fixture.dir.join("home"), "git.corp").unwrap();
    let network = fixture.start("offline", &["api.anthropic.com"]);
    assert!(!network.policy.decide("git.corp", 443));
}

#[test]
fn a_denied_host_is_one_event_of_a_run_with_host_port_profile_and_the_guide() {
    let fixture = Fixture::new();
    let network = fixture.start("worktree", &[]);
    for _ in 0..2 {
        let answer = send(&network, &connect_request("evil.invalid", 443, ""));
        assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    }
    let file = fixture.run_file();
    let events: Vec<serde_json::Value> = file
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(events.len(), 2, "{file}");
    assert_eq!(events[0]["type"], "run.started");
    assert_eq!(events[0]["profiles"][0], "sandbox@1");
    assert_eq!(events[0]["v"], 1);
    let denied = &events[1];
    assert_eq!(denied["type"], "sandbox.denied");
    assert_eq!(
        denied["sandbox"],
        serde_json::json!({"host": "evil.invalid", "port": 443, "profile": "worktree"})
    );
    assert_eq!(denied["links"][0]["url"], super::super::denials::GUIDE);
    network.ended();
    let mut reducer = Reducer::new();
    for line in fixture.run_file().lines() {
        reducer.push_line(line);
    }
    let run = reducer.snapshot(0.0, &|_| true).unwrap();
    assert_eq!(run.state.status, "finished");
    let row = run
        .events
        .iter()
        .find(|e| e.kind == "sandbox.denied")
        .unwrap();
    assert_eq!(row.denied.as_ref().unwrap().host, "evil.invalid");
}

#[test]
fn an_allowed_connect_is_a_tunnel_and_socks_reaches_the_same_decider() {
    let fixture = Fixture::new();
    let port = echo();
    let network = fixture.start("worktree", &["127.0.0.1"]);
    let answer = send(&network, &connect_request("127.0.0.1", port, "ping\n"));
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("ping\n"), "{answer}");

    let mut socks = vec![5, 1, 0, 5, 1, 0, 1, 127, 0, 0, 1];
    socks.extend(port.to_be_bytes());
    socks.extend(b"pong\n");
    assert!(send(&network, &socks).ends_with("pong\n"));
    // No payload after a refused request: the proxy closes without reading it, and Windows
    // answers unread data with a reset that loses the reply.
    socks.truncate(socks.len() - b"pong\n".len());
    socks[7..11].copy_from_slice(&[10, 0, 0, 1]);
    assert_eq!(send(&network, &socks).as_bytes()[3], 2, "refused");
}

#[test]
fn a_plain_request_goes_to_the_decided_host_in_origin_form() {
    let fixture = Fixture::new();
    let port = echo();
    let network = fixture.start("worktree", &["127.0.0.1"]);
    let request = format!("GET http://127.0.0.1:{port}/a HTTP/1.1\r\nHost: evil.invalid\r\n\r\n");
    assert_eq!(send(&network, request.as_bytes()), "GET /a HTTP/1.1\r\n");
}

#[test]
fn a_name_does_not_lead_to_this_machine() {
    assert!(local("127.0.0.1".parse().unwrap()));
    assert!(local("::ffff:127.0.0.1".parse().unwrap()));
    assert!(local("169.254.169.254".parse().unwrap()));
    assert!(!local("10.0.0.1".parse().unwrap()), "an Artifactory");
}

#[test]
fn the_users_proxy_is_used_except_for_no_proxy_hosts() {
    let parent = Parent::of(|name| match name {
        "HTTPS_PROXY" => Some("http://me:pw@proxy.corp:3128/".into()),
        "NO_PROXY" => Some(".corp, localhost".into()),
        _ => None,
    });
    assert_eq!(parent.for_host("github.com"), Some("proxy.corp:3128"));
    assert_eq!(parent.for_host("git.corp"), None);
    assert_eq!(parent.authorization.as_deref(), Some("Basic bWU6cHc="));
}

#[test]
fn a_persisted_proxy_is_gone_once_its_process_ended() {
    let fixture = Fixture::new();
    let network = fixture.start("worktree", &[]);
    let dir = fixture.dir.join("state");
    network.persist(&dir, "t1").unwrap();
    let file = dir.join("net-t1.json");
    let spec: NetworkSpec = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(spec.port, network.port());
    network.ended();
    assert!(!file.exists());
}
