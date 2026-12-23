use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use poimen_relay::{Config, Log};

const USAGE: &str = "\
usage: poimen-relay --listen <addr> --token-file <path> [options]

  --listen <addr>                  address to listen on, such as 0.0.0.0:8443
  --token-file <path>              file with the access token a machine has to present
  --tls-cert <path>                PEM certificate chain (without it, a reverse proxy terminates TLS)
  --tls-key <path>                 PEM private key of the certificate
  --max-frame-bytes <n>            largest payload of one frame (default 1048576)
  --max-connections-per-ip <n>     most open connections from one address (default 32)
  --max-connections <n>            most open connections in all (default 512)
  --heartbeat-secs <n>             seconds between pings (default 20)
  --idle-timeout-secs <n>          close a connection silent this long (default 60)";

struct Args {
    listen: String,
    token_file: PathBuf,
    tls_cert: Option<PathBuf>,
    tls_key: Option<PathBuf>,
    max_frame_bytes: Option<usize>,
    max_connections_per_ip: Option<usize>,
    max_connections: Option<usize>,
    heartbeat_secs: Option<u64>,
    idle_timeout_secs: Option<u64>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut listen = None;
    let mut token_file = None;
    let mut parsed = Args {
        listen: String::new(),
        token_file: PathBuf::new(),
        tls_cert: None,
        tls_key: None,
        max_frame_bytes: None,
        max_connections_per_ip: None,
        max_connections: None,
        heartbeat_secs: None,
        idle_timeout_secs: None,
    };
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        let number = |v: String| v.parse().map_err(|_| format!("{flag}: not a number: {v}"));
        match flag.as_str() {
            "--listen" => listen = Some(value()?),
            "--token-file" => token_file = Some(PathBuf::from(value()?)),
            "--tls-cert" => parsed.tls_cert = Some(PathBuf::from(value()?)),
            "--tls-key" => parsed.tls_key = Some(PathBuf::from(value()?)),
            "--max-frame-bytes" => parsed.max_frame_bytes = Some(number(value()?)?),
            "--max-connections-per-ip" => parsed.max_connections_per_ip = Some(number(value()?)?),
            "--max-connections" => parsed.max_connections = Some(number(value()?)?),
            "--heartbeat-secs" => parsed.heartbeat_secs = Some(number(value()?)? as u64),
            "--idle-timeout-secs" => parsed.idle_timeout_secs = Some(number(value()?)? as u64),
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    parsed.listen = listen.ok_or("--listen is required")?;
    parsed.token_file = token_file.ok_or("--token-file is required")?;
    if parsed.tls_cert.is_some() != parsed.tls_key.is_some() {
        return Err("--tls-cert and --tls-key go together".into());
    }
    Ok(parsed)
}

fn config(args: &Args) -> Result<Config, String> {
    let token = std::fs::read_to_string(&args.token_file)
        .map_err(|e| format!("cannot read {}: {e}", args.token_file.display()))?;
    let token = token.trim();
    if token.is_empty() {
        return Err(format!("{} is empty", args.token_file.display()));
    }
    let mut config = Config::new(token);
    if let Some(n) = args.max_frame_bytes {
        config.max_frame_bytes = n;
    }
    if let Some(n) = args.max_connections_per_ip {
        config.max_connections_per_ip = n;
    }
    if let Some(n) = args.max_connections {
        config.max_connections = n;
    }
    if let Some(n) = args.heartbeat_secs {
        config.heartbeat_interval = Duration::from_secs(n.max(1));
    }
    if let Some(n) = args.idle_timeout_secs {
        config.idle_timeout = Duration::from_secs(n.max(1));
    }
    if let (Some(cert), Some(key)) = (&args.tls_cert, &args.tls_key) {
        config.tls = Some(poimen_relay::tls_config(cert, key).map_err(|e| format!("TLS: {e}"))?);
    }
    Ok(config)
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("poimen-relay: {message}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = match config(&args) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("poimen-relay: {message}");
            return ExitCode::FAILURE;
        }
    };
    let listener = match tokio::net::TcpListener::bind(&args.listen).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("poimen-relay: cannot listen on {}: {e}", args.listen);
            return ExitCode::FAILURE;
        }
    };
    let tls = if config.tls.is_some() {
        "TLS"
    } else {
        "plain, TLS from a proxy"
    };
    eprintln!("poimen-relay: listening on {} ({tls})", args.listen);
    match poimen_relay::serve(listener, config, Log::stderr()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("poimen-relay: {e}");
            ExitCode::FAILURE
        }
    }
}
