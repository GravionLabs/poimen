//! The repositories of a source root and their clone (#1717, ADR 0030 "Repository list and
//! clone"). GitHub lists with `gh repo list <owner>` and clones with `gh repo clone`; Azure DevOps
//! lists with `az repos list` (the client of `azure_devops`) and clones with `git clone
//! <remoteUrl>`, where git's credential helper answers: no token is read, sent or put in a URL.
//! The target is `<root>/<folder>`; a clone never goes into an existing directory that is not a
//! clone of the same repository.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use poimen_protocol::{RepoCloneResult, RepoListItem, RepoListResult};
use serde::Deserialize;

use crate::azure_devops::{self, AzError, AzRepo, Client};
use crate::git_command::git_outside;
use crate::github::{Output, parse_remote};
use crate::multi_task::folder_name;
use crate::remote::{self, Remote};
use crate::repos::{EnsureError, Gh, check_clone_with, origin_url};
use crate::source_roots::{self, SourceRoot};

/// How many repositories `gh repo list` returns at most (it pages itself up to this limit).
pub const GH_LIMIT: usize = 1000;

/// Runs `git clone`; faked in tests, so no test needs the network.
pub trait GitRunner: Send + Sync {
    /// Runs `git` with `args`. `ErrorKind::NotFound` means `git` is not installed.
    fn run(&self, args: &[String]) -> io::Result<Output>;
}

/// The real `git`, without a time limit (a clone may take long) and without prompts.
pub struct SystemGit;

impl GitRunner for SystemGit {
    fn run(&self, args: &[String]) -> io::Result<Output> {
        let out = git_outside(OsStr::new("git"), args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .stdin(Stdio::null())
            .output()?;
        Ok(Output {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// An `az` runner the server can swap (tests fake it).
#[derive(Clone)]
pub struct SharedAz(pub Arc<dyn azure_devops::Runner + Send + Sync>);

impl azure_devops::Runner for SharedAz {
    fn az(&self, args: &[String]) -> io::Result<Output> {
        self.0.az(args)
    }

    fn now(&self) -> std::time::Duration {
        self.0.now()
    }
}

/// What a call needs: the providers' CLIs, git and the home.
pub struct Tools<'a> {
    pub gh: &'a dyn Gh,
    pub az: &'a Client<SharedAz>,
    pub git: &'a dyn GitRunner,
    pub home: Option<&'a Path>,
}

/// A repository as a provider lists it.
struct Listed {
    name: String,
    archived: bool,
    description: Option<String>,
    /// The URL `git clone` takes (Azure DevOps only).
    remote_url: String,
}

/// The owner of a GitHub root, the organization and project of an Azure DevOps root.
fn root_remote(root: &SourceRoot) -> Result<Remote, EnsureError> {
    let bad = || EnsureError::Invalid(format!("the source root url {:?} is not valid", root.url));
    match root.provider.as_str() {
        "github" => Ok(Remote::GitHub {
            owner: root.url.rsplit('/').next().ok_or_else(bad)?.to_owned(),
        }),
        "azure-devops" => remote::parse(&format!("{}/_git/x", root.url)).ok_or_else(bad),
        other => Err(EnsureError::Invalid(format!("unknown provider {other:?}"))),
    }
}

fn gh_error(e: &io::Error) -> EnsureError {
    match e.kind() {
        io::ErrorKind::NotFound => EnsureError::Failed("gh is not installed".into()),
        _ => EnsureError::Failed(format!("gh could not be started: {e}")),
    }
}

fn az_error(e: &AzError) -> EnsureError {
    let text = match e {
        AzError::AzMissing => "az is not installed".to_owned(),
        AzError::ExtensionMissing => "the azure-devops extension of az is missing".to_owned(),
        AzError::NotLoggedIn => "az is not logged in".to_owned(),
        AzError::Offline => "Azure DevOps cannot be reached".to_owned(),
        AzError::NotFound => "the organization or project was not found".to_owned(),
        AzError::Other { message } => message.clone(),
    };
    match e.fix() {
        Some(fix) => EnsureError::Failed(format!("{text}; run {fix}")),
        None => EnsureError::Failed(text),
    }
}

#[derive(Deserialize)]
struct GhRepo {
    name: String,
    #[serde(default, rename = "isArchived")]
    is_archived: bool,
    #[serde(default)]
    description: Option<String>,
}

fn list_github(tools: &Tools, owner: &str) -> Result<Vec<Listed>, EnsureError> {
    let args = [
        "repo",
        "list",
        owner,
        "--limit",
        &GH_LIMIT.to_string(),
        "--json",
        "name,isArchived,description",
    ]
    .map(str::to_owned);
    let out = tools.gh.run(&args).map_err(|e| gh_error(&e))?;
    if out.code != Some(0) {
        return Err(EnsureError::Failed(format!(
            "gh repo list {owner} failed: {}",
            out.stderr.trim()
        )));
    }
    let repos: Vec<GhRepo> = serde_json::from_str(&out.stdout)
        .map_err(|e| EnsureError::Failed(format!("unexpected output of gh repo list: {e}")))?;
    Ok(repos
        .into_iter()
        .map(|r| Listed {
            name: r.name,
            archived: r.is_archived,
            description: r.description.filter(|d| !d.trim().is_empty()),
            remote_url: String::new(),
        })
        .collect())
}

fn list_azure(
    tools: &Tools,
    organization: &str,
    project: &str,
) -> Result<Vec<Listed>, EnsureError> {
    let repos: Vec<AzRepo> = tools
        .az
        .repos(organization, project)
        .map_err(|e| az_error(&e))?;
    Ok(repos
        .into_iter()
        .map(|r| Listed {
            name: r.name,
            archived: r.is_disabled,
            description: None,
            remote_url: r.remote_url,
        })
        .collect())
}

fn list_provider(tools: &Tools, root: &SourceRoot) -> Result<Vec<Listed>, EnsureError> {
    match root_remote(root)? {
        Remote::GitHub { owner } => list_github(tools, &owner),
        Remote::AzureDevOps {
            organization,
            project,
        } => list_azure(tools, &organization, &project),
    }
}

/// Whether the `origin` URL `url` is the repository `name` of `root`.
fn is_origin(root: &Remote, url: &str, name: &str) -> bool {
    let same_name = |found: Option<String>| found.is_some_and(|n| n.eq_ignore_ascii_case(name));
    match root {
        Remote::GitHub { .. } => {
            remote::parse(url).is_some_and(|r| r.same(root))
                && same_name(parse_remote(url).map(|r| r.name))
        }
        Remote::AzureDevOps { .. } => {
            remote::parse(url).is_some_and(|r| r.same(root))
                && same_name(remote::azure_repo_name(url))
        }
    }
}

/// The directories one level below `base` that are git clones, with their `origin` URL.
fn clones_below(base: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(base) else {
        return Vec::new();
    };
    let mut found: Vec<(PathBuf, String)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join(".git").exists())
        .filter_map(|p| origin_url(&p).ok().map(|url| (p, url)))
        .collect();
    found.sort();
    found
}

/// The repositories of `root` and which of them are cloned below it (by `origin`, [`Remote::same`]
/// and the repository name, in a directory of any name). Reads only.
pub fn list(tools: &Tools, root: &SourceRoot) -> Result<RepoListResult, EnsureError> {
    let kind = root_remote(root)?;
    let base = source_roots::root_dir(root, tools.home);
    let mut listed = list_provider(tools, root)?;
    listed.sort_by_key(|r| r.name.to_lowercase());
    let truncated = root.provider == "github" && listed.len() >= GH_LIMIT;
    let clones = clones_below(&base);
    let repos = listed
        .into_iter()
        .map(|r| {
            let folder = folder_name(&r.name);
            let target = base.join(&folder);
            // The directory of the folder name first, then any other clone of the repository.
            let at = clones
                .iter()
                .filter(|(_, url)| is_origin(&kind, url, &r.name))
                .min_by_key(|(p, _)| *p != target)
                .map(|(p, _)| p.to_string_lossy().into_owned());
            RepoListItem {
                name: r.name,
                folder,
                cloned: at.is_some(),
                cloned_path: at,
                archived: r.archived,
                description: r.description,
            }
        })
        .collect();
    Ok(RepoListResult {
        path: root.path.clone(),
        provider: root.provider.clone(),
        url: root.url.clone(),
        dir: base.to_string_lossy().into_owned(),
        repos,
        truncated,
    })
}

/// Whether git's message says the credentials were missing or refused.
fn is_auth_failure(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    [
        "authentication failed",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "permission denied",
        "http 401",
        "http 403",
        "returned error: 401",
        "returned error: 403",
        "access denied",
        "tf400813",
        "not logged in",
        "gh auth login",
    ]
    .iter()
    .any(|n| lower.contains(n))
}

fn clone_failed(what: &str, stderr: &str, hint: &str) -> EnsureError {
    let message = stderr.trim();
    if is_auth_failure(message) {
        EnsureError::Failed(format!("{what} failed: {message}\n{hint}"))
    } else {
        EnsureError::Failed(format!("{what} failed: {message}"))
    }
}

/// Clones the repository `name` of `root` into `<root>/<folder>`. An existing target that is a
/// clone of the repository is reported as such; any other existing target stops with its path.
pub fn clone(tools: &Tools, root: &SourceRoot, name: &str) -> Result<RepoCloneResult, EnsureError> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        return Err(EnsureError::Invalid(format!(
            "{name:?} is not a repository name"
        )));
    }
    let kind = root_remote(root)?;
    let base = source_roots::root_dir(root, tools.home);
    if !base.is_absolute() {
        return Err(EnsureError::Invalid(format!(
            "the source root path {:?} is not absolute",
            root.path
        )));
    }
    let target = base.join(folder_name(name));
    let shown = target.to_string_lossy().into_owned();
    // What to run, found before the target is looked at: a repository the provider does not list
    // is not cloned.
    let (clone_args, what, hint, runner): (Vec<String>, String, &str, Runner) = match &kind {
        Remote::GitHub { owner } => {
            let listed = list_github(tools, owner)?;
            find(&listed, name)?;
            (
                vec![
                    "repo".into(),
                    "clone".into(),
                    format!("{owner}/{name}"),
                    shown.clone(),
                ],
                format!("gh repo clone {owner}/{name}"),
                "Sign in with `gh auth login`; poimen does not retry with a token.",
                Runner::Gh,
            )
        }
        Remote::AzureDevOps {
            organization,
            project,
        } => {
            let listed = list_azure(tools, organization, project)?;
            let found = find(&listed, name)?;
            if !found.remote_url.starts_with("https://") {
                return Err(EnsureError::Failed(format!(
                    "Azure DevOps gave no https clone URL for {name}"
                )));
            }
            (
                vec![
                    "clone".into(),
                    "--".into(),
                    found.remote_url.clone(),
                    shown.clone(),
                ],
                format!("git clone {name}"),
                "Sign in with `az login` or set up git's credential helper (for example Git \
                 Credential Manager); poimen does not retry with a token in the URL.",
                Runner::Git,
            )
        }
    };
    // `symlink_metadata`: a dangling link is something at the target too.
    if std::fs::symlink_metadata(&target).is_ok() {
        check_clone_with(&target, &format!("{} {name}", root.url), |url| {
            is_origin(&kind, url, name)
        })
        .map_err(EnsureError::Occupied)?;
        return Ok(RepoCloneResult {
            path: shown,
            cloned: false,
        });
    }
    std::fs::create_dir_all(&base).map_err(|e| {
        EnsureError::Failed(format!("{} could not be created: {e}", base.display()))
    })?;
    let run = match runner {
        Runner::Gh => tools.gh.run(&clone_args),
        Runner::Git => tools.git.run(&clone_args),
    };
    match run {
        Ok(out) if out.code == Some(0) => Ok(RepoCloneResult {
            path: shown,
            cloned: true,
        }),
        Ok(out) => Err(clone_failed(&what, &out.stderr, hint)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(EnsureError::Failed(match runner {
            Runner::Gh => "gh is not installed".into(),
            Runner::Git => "git is not installed".into(),
        })),
        Err(e) => Err(EnsureError::Failed(format!(
            "{what} could not be started: {e}"
        ))),
    }
}

#[derive(Clone, Copy)]
enum Runner {
    Gh,
    Git,
}

fn find<'a>(listed: &'a [Listed], name: &str) -> Result<&'a Listed, EnsureError> {
    let found = listed
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| EnsureError::Invalid(format!("{name} is not a repository of this root")))?;
    if found.archived {
        return Err(EnsureError::Invalid(format!(
            "{name} is archived or disabled and is not cloned here"
        )));
    }
    Ok(found)
}
