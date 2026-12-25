//! `poimen-pty-host`: started by `poimen-server` with one [`HostStart`] line on stdin; answers
//! with `hello` (or `error`) on stdout and serves its endpoint until it ends (ADR 0009,
//! `docs/protocol.md`, "Host protocol").
//!
//! [`HostStart`]: poimen_protocol::host::HostStart

use std::io::Write;

use poimen_protocol::host::HostMessage;
use poimen_pty_host::{Host, read_start, version_line, write_message};

const HELP: &str = "\
usage:
  poimen-pty-host               read the start line from stdin and run the host
  poimen-pty-host --version     print the version and the host protocol version
  poimen-pty-host --help, -h    print this usage";

/// One line `<UTC timestamp> poimen-pty-host <message>` on stderr.
fn log(message: &str) {
    eprintln!(
        "{} poimen-pty-host {message}",
        poimen_protocol::files::utc_now()
    );
}

/// A panic is one line on stderr, as in `server.log`, in place of Rust's own text; a write that
/// fails is ignored, so the process ends as before.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let line = poimen_protocol::panic_line::hook_line(info);
        let _ = writeln!(std::io::stderr(), "{line}");
    }));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {}
        Some("--version") => {
            println!("{}", version_line());
            return;
        }
        Some("--help" | "-h") => {
            println!("{HELP}");
            return;
        }
        Some(other) => {
            eprintln!("poimen-pty-host: unknown argument {other}\n{HELP}");
            std::process::exit(2);
        }
    }
    install_panic_hook();
    let mut stdout = std::io::stdout();
    let started = read_start(std::io::stdin()).and_then(|start| Host::start(&start));
    let host = match started {
        Ok(host) => host,
        Err(message) => {
            eprintln!("poimen-pty-host: {message}");
            let _ = write_message(&mut stdout, &HostMessage::Error { message });
            std::process::exit(1);
        }
    };
    let _ = write_message(&mut stdout, &host.hello());
    // Stderr is the server's `hosts/<terminal id>.log`; no output, input or environment here.
    log(&host.start_line());
    let reason = host.serve();
    log(&format!("ended: {reason}"));
    // Threads blocked on the PTY or on a client stay behind; ending the process ends them.
    std::process::exit(0);
}
