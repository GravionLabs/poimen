//! The network of a sandboxed process (ADR 0044): a proxy on a loopback port that `srt` sends
//! every connection of the sandbox to. It decides each request against the profile's allowlist
//! and, in `worktree`, the user's own hosts, read anew for each, and writes what it refuses to a
//! run ([`super::denials`]). It speaks HTTP (`CONNECT` and plain requests) and SOCKS5.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use poimen_core::sandbox_hosts;
use serde::{Deserialize, Serialize};

use super::denials::DenialLog;
use crate::store;

/// Connections served at once; more are closed.
const MAX_CONNECTIONS: usize = 256;
const MAX_HEAD: u64 = 64 * 1024;
/// How long a client has for its request, and an upstream to answer a connect.
const WAIT: Duration = Duration::from_secs(30);

/// What a proxy needs, also to start again on its port after a server restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NetworkSpec {
    /// The profile's name.
    pub profile: String,
    /// The hosts of the profile.
    pub allowed: Vec<String>,
    /// Whether the user's own hosts are reached too.
    pub user_hosts: bool,
    pub cwd: PathBuf,
    /// Names the run of the denials.
    pub title: String,
    pub home: Option<PathBuf>,
    pub events_dir: Option<PathBuf>,
    /// 0 takes a free one.
    pub port: u16,
}

/// The proxy of the user's environment (`HTTPS_PROXY`), which allowed requests go through.
#[derive(Debug, Clone, Default)]
struct Parent {
    address: Option<String>,
    authorization: Option<String>,
    no_proxy: Vec<String>,
}

impl Parent {
    fn of(var: impl Fn(&str) -> Option<String>) -> Self {
        let first = |names: [&str; 2]| names.iter().find_map(|n| var(n).filter(|v| !v.is_empty()));
        let url =
            first(["HTTPS_PROXY", "https_proxy"]).or_else(|| first(["HTTP_PROXY", "http_proxy"]));
        let no_proxy = first(["NO_PROXY", "no_proxy"]).unwrap_or_default();
        let no_proxy = no_proxy
            .split(',')
            .map(|h| h.trim().trim_start_matches(['*', '.']).to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
        let Some(url) = url else {
            return Self::default();
        };
        let authority = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
        let authority = authority.split('/').next().unwrap_or_default();
        let (user, address) = match authority.rsplit_once('@') {
            Some((user, address)) => (Some(user), address),
            None => (None, authority),
        };
        Self {
            address: Some(address.to_owned()),
            authorization: user.map(|u| format!("Basic {}", STANDARD.encode(u))),
            no_proxy,
        }
    }

    fn for_host(&self, host: &str) -> Option<&str> {
        let direct = self.no_proxy.iter().any(|n| {
            host.strip_suffix(n.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        });
        self.address.as_deref().filter(|_| !direct)
    }
}

struct Policy {
    spec: NetworkSpec,
    parent: Parent,
    log: Mutex<DenialLog>,
}

impl Policy {
    /// Whether the request passes; a refused one is written to the run.
    fn decide(&self, host: &str, port: u16) -> bool {
        let spec = &self.spec;
        let user = || match &spec.home {
            Some(home) if spec.user_hosts => sandbox_hosts::user_hosts(home),
            _ => Vec::new(),
        };
        let passes = sandbox_hosts::allows(&spec.allowed, host, port)
            || sandbox_hosts::allows(&user(), host, port);
        if !passes {
            let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
            if let Err(e) = log.denied(host, port) {
                eprintln!("poimen-server: the denied host {host} was not recorded: {e}");
            }
        }
        passes
    }
}

/// A running proxy; dropping it stops it accepting.
pub struct Network {
    policy: Arc<Policy>,
    port: u16,
    stopped: Arc<AtomicBool>,
    /// The file that brings it back after a restart, once written.
    file: Mutex<Option<PathBuf>>,
}

impl std::fmt::Debug for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Network(port {})", self.port)
    }
}

impl PartialEq for Network {
    fn eq(&self, other: &Self) -> bool {
        self.port == other.port
    }
}

impl Eq for Network {}

impl Network {
    pub(crate) fn start(mut spec: NetworkSpec) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, spec.port))?;
        let port = listener.local_addr()?.port();
        spec.port = port;
        let log = DenialLog::new(
            spec.events_dir.clone(),
            spec.cwd.clone(),
            spec.title.clone(),
            spec.profile.clone(),
        );
        let policy = Arc::new(Policy {
            parent: Parent::of(|name| std::env::var(name).ok()),
            log: Mutex::new(log),
            spec,
        });
        let stopped = Arc::new(AtomicBool::new(false));
        let (served, stop) = (Arc::clone(&policy), Arc::clone(&stopped));
        thread::Builder::new()
            .name("sandbox-proxy".into())
            .spawn(move || accept(&listener, &served, &stop))?;
        Ok(Self {
            policy,
            port,
            stopped,
            file: Mutex::new(None),
        })
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// Writes `net-<terminal>.json` into `dir` (which no sandboxed process writes).
    pub(crate) fn persist(&self, dir: &std::path::Path, terminal_id: &str) -> io::Result<()> {
        let file = dir.join(format!("net-{terminal_id}.json"));
        std::fs::create_dir_all(dir)?;
        store::write_private(&file, &serde_json::to_vec(&self.policy.spec)?)?;
        self.owns(file, terminal_id);
        Ok(())
    }

    /// The proxy of `terminal_id`, brought back by `file`.
    pub(crate) fn owns(&self, file: PathBuf, terminal_id: &str) {
        let log = &self.policy.log;
        log.lock().unwrap_or_else(PoisonError::into_inner).terminal = terminal_id.to_owned();
        *self.file.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
    }

    /// The process ended: the run is finished and nothing brings the proxy back. A server that
    /// only stops does not call this.
    pub(crate) fn ended(&self) {
        let log = &self.policy.log;
        log.lock().unwrap_or_else(PoisonError::into_inner).finish();
        if let Some(file) = self
            .file
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = std::fs::remove_file(file);
        }
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        // Wakes the accept loop.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
    }
}

fn accept(listener: &TcpListener, policy: &Arc<Policy>, stopped: &AtomicBool) {
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else {
            // Out of descriptors: not a busy loop.
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            open.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let (policy, counted) = (Arc::clone(policy), Arc::clone(&open));
        let spawned = thread::Builder::new().spawn(move || {
            // A broken request ends its connection, nothing else.
            let _ = serve(stream, &policy);
            counted.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            open.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn serve(client: TcpStream, policy: &Policy) -> io::Result<()> {
    client.set_read_timeout(Some(WAIT))?;
    let mut reader = BufReader::new(client.try_clone()?);
    match reader.fill_buf()?.first() {
        Some(5) => socks(client, reader, policy),
        Some(_) => http(client, reader, policy),
        None => Ok(()),
    }
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_owned())
}

/// The host of a request as it is decided: lower case, without brackets or a trailing dot, and
/// nothing that is not part of a name or an address.
fn clean(host: &str) -> io::Result<String> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    sandbox_hosts::valid_host(host).map_err(|e| invalid(&e))
}

/// `host:port` of an authority; `default` without a port.
fn authority(text: &str, default: u16) -> io::Result<(String, u16)> {
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => {
            (host, port.parse().map_err(|_| invalid("port"))?)
        }
        _ => (text, default),
    };
    Ok((clean(host)?, port))
}

fn head(reader: &mut BufReader<TcpStream>) -> io::Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut limited = reader.take(MAX_HEAD);
    loop {
        let mut line = String::new();
        if limited.read_line(&mut line)? == 0 || !line.ends_with('\n') {
            return Err(invalid("incomplete head"));
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            return Ok(lines);
        }
        lines.push(line.to_owned());
    }
}

fn answer(mut client: &TcpStream, status: &str, body: &str) -> io::Result<()> {
    let length = body.len();
    write!(
        client,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )
}

fn refuse(client: &TcpStream, host: &str, port: u16) -> io::Result<()> {
    let body = format!("poimen sandbox: {host}:{port} is not allowed\n");
    answer(client, "403 Forbidden", &body)
}

fn http(client: TcpStream, mut reader: BufReader<TcpStream>, policy: &Policy) -> io::Result<()> {
    let lines = head(&mut reader)?;
    let mut request = lines
        .first()
        .ok_or_else(|| invalid("no request"))?
        .split(' ');
    let (Some(method), Some(target), Some(version)) =
        (request.next(), request.next(), request.next())
    else {
        return answer(&client, "400 Bad Request", "bad request\n");
    };
    if method == "CONNECT" {
        let (host, port) = authority(target, 443)?;
        if !policy.decide(&host, port) {
            return refuse(&client, &host, port);
        }
        let Ok(upstream) = tunnel(policy, &host, port) else {
            return answer(&client, "502 Bad Gateway", "unreachable\n");
        };
        (&client).write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
        return relay(reader, client, upstream);
    }
    let Some(rest) = target.strip_prefix("http://") else {
        return answer(&client, "400 Bad Request", "not a proxy request\n");
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (name, path) = rest.split_at(end);
    let (host, port) = authority(name, 80)?;
    if !policy.decide(&host, port) {
        return refuse(&client, &host, port);
    }
    let parent = policy.parent.for_host(&host);
    let upstream = match parent {
        Some(address) => TcpStream::connect(address),
        None => connect(&host, port),
    };
    let Ok(mut upstream) = upstream else {
        return answer(&client, "502 Bad Gateway", "unreachable\n");
    };
    let slash = if path.starts_with('/') { "" } else { "/" };
    let target = match parent {
        Some(_) => target.to_owned(),
        None => format!("{slash}{path}"),
    };
    // The host that was decided is the one the server reads, and one request per connection:
    // a second one would not be decided.
    let mut forward =
        format!("{method} {target} {version}\r\nHost: {name}\r\nConnection: close\r\n");
    for line in &lines[1..] {
        let header = line
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if ![
            "host",
            "connection",
            "proxy-connection",
            "proxy-authorization",
        ]
        .contains(&header.as_str())
        {
            forward.push_str(line);
            forward.push_str("\r\n");
        }
    }
    if let (Some(_), Some(value)) = (parent, &policy.parent.authorization) {
        forward.push_str(&format!("Proxy-Authorization: {value}\r\n"));
    }
    forward.push_str("\r\n");
    upstream.write_all(forward.as_bytes())?;
    relay(reader, client, upstream)
}

fn socks(client: TcpStream, mut reader: BufReader<TcpStream>, policy: &Policy) -> io::Result<()> {
    let mut greeting = [0; 2];
    reader.read_exact(&mut greeting)?;
    let mut methods = vec![0; usize::from(greeting[1])];
    reader.read_exact(&mut methods)?;
    // No authentication.
    (&client).write_all(&[5, 0])?;
    let mut request = [0; 4];
    reader.read_exact(&mut request)?;
    let [5, 1, _, kind] = request else {
        return Err(invalid("only connect"));
    };
    let host = match kind {
        1 => {
            let mut address = [0; 4];
            reader.read_exact(&mut address)?;
            Ipv4Addr::from(address).to_string()
        }
        4 => {
            let mut address = [0; 16];
            reader.read_exact(&mut address)?;
            Ipv6Addr::from(address).to_string()
        }
        3 => {
            let mut length = [0];
            reader.read_exact(&mut length)?;
            let mut name = vec![0; usize::from(length[0])];
            reader.read_exact(&mut name)?;
            clean(&String::from_utf8_lossy(&name))?
        }
        _ => return Err(invalid("address type")),
    };
    let mut port = [0; 2];
    reader.read_exact(&mut port)?;
    let port = u16::from_be_bytes(port);
    let reply = |code| (&client).write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]);
    if !policy.decide(&host, port) {
        // Not allowed by the ruleset.
        return reply(2);
    }
    let Ok(upstream) = tunnel(policy, &host, port) else {
        return reply(4);
    };
    reply(0)?;
    relay(reader, client, upstream)
}

/// A stream to `host`:`port`, through the user's proxy when there is one.
fn tunnel(policy: &Policy, host: &str, port: u16) -> io::Result<TcpStream> {
    let Some(address) = policy.parent.for_host(host) else {
        return connect(host, port);
    };
    let mut upstream = TcpStream::connect(address)?;
    upstream.set_read_timeout(Some(WAIT))?;
    let name = match host.contains(':') {
        true => format!("[{host}]:{port}"),
        false => format!("{host}:{port}"),
    };
    let mut request = format!("CONNECT {name} HTTP/1.1\r\nHost: {name}\r\n");
    if let Some(value) = &policy.parent.authorization {
        request.push_str(&format!("Proxy-Authorization: {value}\r\n"));
    }
    request.push_str("\r\n");
    upstream.write_all(request.as_bytes())?;
    // Byte by byte: what follows the head belongs to the tunnel.
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() as u64 > MAX_HEAD || upstream.read(&mut byte)? == 0 {
            return Err(invalid("the proxy closed"));
        }
        head.push(byte[0]);
    }
    if head.split(|b| *b == b' ').nth(1) != Some(b"200") {
        return Err(invalid("the proxy refused"));
    }
    upstream.set_read_timeout(None)?;
    Ok(upstream)
}

/// A direct stream. A name never leads to this machine or its link: only an address written
/// out, or `localhost`, does (and only when it is on the list).
fn connect(host: &str, port: u16) -> io::Result<TcpStream> {
    let written = host.parse::<IpAddr>().is_ok() || host == "localhost";
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()?
        .filter(|a| written || !local(a.ip()))
        .collect();
    let mut last = invalid("no address to reach");
    for address in addresses {
        match TcpStream::connect_timeout(&address, WAIT) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            ip.is_loopback() || ip.is_unspecified() || ip.is_link_local() || ip.is_multicast()
        }
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unicast_link_local()
                || ip.is_multicast()
        }
    }
}

/// Copies both ways until both ends are done.
fn relay(
    mut from_client: BufReader<TcpStream>,
    mut client: TcpStream,
    mut upstream: TcpStream,
) -> io::Result<()> {
    client.set_read_timeout(None)?;
    let (mut to_upstream, mut from_upstream) = (upstream.try_clone()?, upstream.try_clone()?);
    let sending = thread::Builder::new().spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_upstream);
        let _ = to_upstream.shutdown(Shutdown::Write);
    })?;
    let _ = io::copy(&mut from_upstream, &mut client);
    let _ = client.shutdown(Shutdown::Write);
    let _ = sending.join();
    let _ = upstream.flush();
    Ok(())
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
