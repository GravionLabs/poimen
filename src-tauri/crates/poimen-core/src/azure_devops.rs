//! Read client for Azure DevOps over the `az` CLI with the `azure-devops` extension (ADR 0030,
//! "The provider client"), shaped like `github.rs`.
//!
//! `az` is started with an argv (never a shell) and the login-shell `PATH`. No token is handled
//! here: the CLI owns the login, and argv never carries a secret. poimen never runs
//! `az devops configure --defaults`, `az login` or an extension install; a missing piece is an
//! [`AzError`] with the command that fixes it.

use std::collections::HashMap;
use std::io;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::github::Output;
use crate::gui_path;
use crate::remote::azure_url;

/// How long an answer is served without asking `az` again (the CLI has no ETag).
pub const CACHE_TTL: Duration = Duration::from_secs(30);

/// How long one `az` call may run before it is killed.
const AZ_TIMEOUT: Duration = Duration::from_secs(60);

/// How much of stderr an `Other` error keeps.
const MESSAGE_LIMIT: usize = 400;

/// What the frontend gets when a call fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AzError {
    AzMissing,
    ExtensionMissing,
    NotLoggedIn,
    Offline,
    NotFound,
    Other { message: String },
}

impl AzError {
    /// What the user can do about it: the command to run, or for a missing `az` where to get it.
    pub fn fix(&self) -> Option<&'static str> {
        match self {
            AzError::AzMissing => Some("https://aka.ms/installazurecli"),
            AzError::ExtensionMissing => Some("az extension add --name azure-devops"),
            AzError::NotLoggedIn => Some("az login"),
            _ => None,
        }
    }
}

/// The side effects the client needs; faked in tests.
pub trait Runner {
    /// Runs `az` with `args`. `ErrorKind::NotFound` means `az` is not installed.
    fn az(&self, args: &[String]) -> io::Result<Output>;
    /// Runs `az` with `args` and `input` on its standard input. A runner that cannot do this
    /// answers `ErrorKind::Unsupported`.
    fn az_input(&self, _args: &[String], _input: &str) -> io::Result<Output> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
    /// Wall-clock time since the Unix epoch.
    fn now(&self) -> Duration;
}

pub struct SystemRunner;

impl Runner for SystemRunner {
    fn az(&self, args: &[String]) -> io::Result<Output> {
        run_az(args, None)
    }

    fn az_input(&self, args: &[String], input: &str) -> io::Result<Output> {
        run_az(args, Some(input))
    }

    fn now(&self) -> Duration {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
    }
}

fn run_az(args: &[String], input: Option<&str>) -> io::Result<Output> {
    let path = gui_path::child_path();
    // On Windows `az` is `az.cmd`; `resolve_program` honours PATHEXT.
    let program = gui_path::resolve_program("az", &path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "az not found"))?;
    let mut child = gui_path::command(program)
        .args(args)
        .env("PATH", &path)
        .env("NO_COLOR", "1")
        .env("AZURE_CORE_NO_COLOR", "true")
        // Never install an extension behind the user's back, never prompt.
        .env("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no")
        .env("AZURE_CORE_COLLECT_TELEMETRY", "false")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(text), Some(mut pipe)) = (input, child.stdin.take()) {
        let text = text.to_owned();
        std::thread::spawn(move || {
            let _ = io::Write::write_all(&mut pipe, text.as_bytes());
        });
    }
    let read = |pipe: Option<Box<dyn io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut buf);
            }
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let stdout = read(child.stdout.take().map(|p| Box::new(p) as _));
    let stderr = read(child.stderr.take().map(|p| Box::new(p) as _));
    let deadline = Instant::now() + AZ_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "az timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Output {
        code: status.code(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Maps a failed `az` run (non-zero exit) to an error by its stderr.
pub fn map_error(stderr: &str) -> AzError {
    let lower = stderr.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    if has(&[
        "is misspelled or not recognized",
        "not in the 'az' command group",
        "extension is not installed",
        "azure-devops extension",
        "az extension add",
    ]) {
        AzError::ExtensionMissing
    } else if has(&[
        "az login",
        "tf400813",
        "aadsts",
        "interactive authentication is needed",
        "authentication needed",
        "please run 'az login'",
    ]) {
        AzError::NotLoggedIn
    } else if has(&[
        "failed to establish a new connection",
        "max retries exceeded",
        "name or service not known",
        "getaddrinfo failed",
        "temporary failure in name resolution",
        "network is unreachable",
        "connection error",
    ]) {
        AzError::Offline
    } else if has(&[
        "tf200016",
        "tf401019",
        "vs800075",
        "does not exist",
        "not found",
        "http 404",
    ]) {
        AzError::NotFound
    } else {
        let text = stderr.trim();
        let start = text.len().saturating_sub(MESSAGE_LIMIT);
        let start = (start..=text.len())
            .find(|i| text.is_char_boundary(*i))
            .unwrap_or(text.len());
        AzError::Other {
            message: text[start..].to_owned(),
        }
    }
}

/// A repository of a project (`az repos list`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AzRepo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub default_branch: Option<String>,
    #[serde(default)]
    pub is_disabled: bool,
    #[serde(default)]
    pub remote_url: String,
    #[serde(default)]
    pub ssh_url: Option<String>,
    #[serde(default)]
    pub web_url: String,
    #[serde(default)]
    pub project: Option<AzProject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AzProject {
    pub id: String,
    pub name: String,
}

/// Parses the output of `az repos list`.
pub fn parse_repos(stdout: &str) -> Result<Vec<AzRepo>, AzError> {
    serde_json::from_str(stdout).map_err(|e| AzError::Other {
        message: format!("unexpected output of az repos list: {e}"),
    })
}

/// The arguments every call ends with.
const COMMON: [&str; 3] = ["--output", "json", "--only-show-errors"];

fn argv(parts: &[&str], organization: &str, project: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = parts.iter().map(|s| (*s).to_owned()).collect();
    v.push("--organization".into());
    v.push(azure_url(organization, None, None));
    if let Some(project) = project {
        v.push("--project".into());
        v.push(project.to_owned());
    }
    v.extend(COMMON.iter().map(|s| (*s).to_owned()));
    v
}

pub struct Client<R: Runner> {
    runner: R,
    cache: Mutex<HashMap<Vec<String>, (Duration, String)>>,
}

impl Client<SystemRunner> {
    pub fn system() -> Self {
        Self::new(SystemRunner)
    }
}

impl<R: Runner> Client<R> {
    pub fn new(runner: R) -> Self {
        Self {
            runner,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Runs a read command and returns stdout, from the cache for 30 s. Only successes are cached.
    fn read(&self, args: Vec<String>) -> Result<String, AzError> {
        let now = self.runner.now();
        if let Ok(cache) = self.cache.lock()
            && let Some((at, body)) = cache.get(&args)
            && now.saturating_sub(*at) < CACHE_TTL
        {
            return Ok(body.clone());
        }
        let out = self.runner.az(&args).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => AzError::AzMissing,
            io::ErrorKind::TimedOut => AzError::Other {
                message: "az timed out".into(),
            },
            _ => AzError::Other {
                message: format!("could not run az: {e}"),
            },
        })?;
        if out.code != Some(0) {
            return Err(map_error(&out.stderr));
        }
        if let Ok(mut cache) = self.cache.lock() {
            cache.retain(|_, (at, _)| now.saturating_sub(*at) < CACHE_TTL);
            cache.insert(args, (now, out.stdout.clone()));
        }
        Ok(out.stdout)
    }

    /// The repositories of a project: `az repos list`.
    pub fn repos(&self, organization: &str, project: &str) -> Result<Vec<AzRepo>, AzError> {
        let args = argv(&["repos", "list"], organization, Some(project));
        parse_repos(&self.read(args)?)
    }

    /// A read of a REST resource: `az devops invoke` (GET). `route` and `query` are `key=value`
    /// pairs; the caller names what it needs, `api_version` as `7.1`.
    pub fn invoke(
        &self,
        organization: &str,
        area: &str,
        resource: &str,
        route: &[(&str, &str)],
        query: &[(&str, &str)],
        api_version: &str,
    ) -> Result<Value, AzError> {
        let mut parts = vec![
            "devops",
            "invoke",
            "--area",
            area,
            "--resource",
            resource,
            "--api-version",
            api_version,
        ];
        let pairs = |flag: &'static str, kv: &[(&str, &str)]| -> Vec<String> {
            if kv.is_empty() {
                return vec![];
            }
            std::iter::once(flag.to_owned())
                .chain(kv.iter().map(|(k, v)| format!("{k}={v}")))
                .collect()
        };
        let route = pairs("--route-parameters", route);
        let query = pairs("--query-parameters", query);
        parts.extend(route.iter().map(String::as_str));
        parts.extend(query.iter().map(String::as_str));
        let args = argv(&parts, organization, None);
        serde_json::from_str(&self.read(args)?).map_err(|e| AzError::Other {
            message: format!("unexpected output of az devops invoke: {e}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    const REPOS: &str = include_str!("../fixtures/azure-repos.json");

    struct Fake {
        answers: RefCell<VecDeque<io::Result<Output>>>,
        calls: RefCell<Vec<Vec<String>>>,
        clock: Cell<Duration>,
    }

    impl Runner for &Fake {
        fn az(&self, args: &[String]) -> io::Result<Output> {
            self.calls.borrow_mut().push(args.to_vec());
            self.answers
                .borrow_mut()
                .pop_front()
                .expect("unexpected az call")
        }
        fn now(&self) -> Duration {
            self.clock.get()
        }
    }

    fn fake(answers: Vec<io::Result<Output>>) -> Fake {
        Fake {
            answers: RefCell::new(answers.into()),
            calls: RefCell::new(vec![]),
            clock: Cell::new(Duration::from_secs(1_000_000)),
        }
    }

    fn ok(stdout: &str) -> io::Result<Output> {
        Ok(Output {
            code: Some(0),
            stdout: stdout.into(),
            stderr: String::new(),
        })
    }

    fn fail(stderr: &str) -> io::Result<Output> {
        Ok(Output {
            code: Some(1),
            stdout: String::new(),
            stderr: stderr.into(),
        })
    }

    #[test]
    fn repos_argv_has_no_shell_no_secret_and_json_output() {
        let f = fake(vec![ok(REPOS)]);
        Client::new(&f).repos("acme", "FLEX Business").unwrap();
        let calls = f.calls.borrow();
        assert_eq!(
            calls[0],
            [
                "repos",
                "list",
                "--organization",
                "https://dev.azure.com/acme",
                "--project",
                "FLEX Business",
                "--output",
                "json",
                "--only-show-errors"
            ]
        );
        let joined = calls[0].join(" ").to_lowercase();
        for forbidden in ["token", "pat", "password", "login", "configure"] {
            assert!(
                !joined.split_whitespace().any(|w| w == forbidden),
                "{forbidden}"
            );
        }
    }

    #[test]
    fn invoke_argv_is_a_get_with_route_and_query() {
        let f = fake(vec![ok(r#"{"count":0,"value":[]}"#)]);
        let v = Client::new(&f)
            .invoke(
                "FLEX Org",
                "git",
                "repositories",
                &[("project", "FLEX Business")],
                &[("includeLinks", "false")],
                "7.1",
            )
            .unwrap();
        assert_eq!(v["count"], 0);
        assert_eq!(
            f.calls.borrow()[0],
            [
                "devops",
                "invoke",
                "--area",
                "git",
                "--resource",
                "repositories",
                "--api-version",
                "7.1",
                "--route-parameters",
                "project=FLEX Business",
                "--query-parameters",
                "includeLinks=false",
                "--organization",
                "https://dev.azure.com/FLEX%20Org",
                "--output",
                "json",
                "--only-show-errors"
            ]
        );
    }

    #[test]
    fn repos_parse_from_fixture() {
        let repos = parse_repos(REPOS).unwrap();
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0].name, "web");
        assert_eq!(repos[0].default_branch.as_deref(), Some("refs/heads/main"));
        assert_eq!(repos[0].project.as_ref().unwrap().name, "FLEX Business");
        assert!(repos[0].ssh_url.is_some());
        assert!(!repos[0].is_disabled);
        assert!(repos[1].is_disabled);
        assert_eq!(repos[1].default_branch, None);
        assert!(matches!(
            parse_repos("not json"),
            Err(AzError::Other { .. })
        ));
    }

    #[test]
    fn errors_map_from_stderr_samples() {
        let cases = [
            (
                "ERROR: 'repos' is misspelled or not recognized by the system.",
                AzError::ExtensionMissing,
            ),
            (
                "ERROR: Please run 'az login' to setup account.",
                AzError::NotLoggedIn,
            ),
            (
                "TF400813: The user 'x' is not authorized to access this resource.",
                AzError::NotLoggedIn,
            ),
            (
                "Failed to establish a new connection: [Errno -2] Name or service not known",
                AzError::Offline,
            ),
            (
                "TF200016: The following project does not exist: Nope.",
                AzError::NotFound,
            ),
            (
                "ERROR: boom",
                AzError::Other {
                    message: "ERROR: boom".into(),
                },
            ),
        ];
        for (stderr, expected) in cases {
            let f = fake(vec![fail(stderr)]);
            let got = Client::new(&f).repos("acme", "p").unwrap_err();
            assert_eq!(got, expected, "{stderr}");
        }
    }

    #[test]
    fn missing_az_and_timeout_and_fix_commands() {
        let f = fake(vec![Err(io::Error::from(io::ErrorKind::NotFound))]);
        assert_eq!(
            Client::new(&f).repos("a", "p").unwrap_err(),
            AzError::AzMissing
        );
        let f = fake(vec![Err(io::Error::from(io::ErrorKind::TimedOut))]);
        assert!(matches!(
            Client::new(&f).repos("a", "p").unwrap_err(),
            AzError::Other { .. }
        ));
        assert_eq!(
            AzError::ExtensionMissing.fix(),
            Some("az extension add --name azure-devops")
        );
        assert_eq!(AzError::NotLoggedIn.fix(), Some("az login"));
        assert!(AzError::AzMissing.fix().is_some());
        assert_eq!(AzError::Offline.fix(), None);
    }

    #[test]
    fn long_stderr_is_cut_on_a_char_boundary() {
        let AzError::Other { message } = map_error(&"é".repeat(1000)) else {
            panic!("expected Other");
        };
        assert!(message.len() <= MESSAGE_LIMIT + 1);
        assert!(message.chars().all(|c| c == 'é'));
    }

    #[test]
    fn cache_hits_within_ttl_and_expires_after() {
        let f = fake(vec![ok(REPOS), ok("[]")]);
        let client = Client::new(&f);
        assert_eq!(client.repos("acme", "p").unwrap().len(), 2);
        f.clock.set(f.clock.get() + Duration::from_secs(29));
        assert_eq!(client.repos("acme", "p").unwrap().len(), 2);
        assert_eq!(f.calls.borrow().len(), 1);
        f.clock.set(f.clock.get() + Duration::from_secs(2));
        assert_eq!(client.repos("acme", "p").unwrap().len(), 0);
        assert_eq!(f.calls.borrow().len(), 2);
    }

    #[test]
    fn cache_is_keyed_by_argv_and_skips_failures() {
        let f = fake(vec![fail("ERROR: x"), ok(REPOS), ok("[]")]);
        let client = Client::new(&f);
        assert!(client.repos("acme", "p").is_err());
        assert_eq!(client.repos("acme", "p").unwrap().len(), 2);
        assert_eq!(client.repos("acme", "q").unwrap().len(), 0);
        assert_eq!(f.calls.borrow().len(), 3);
    }
}
