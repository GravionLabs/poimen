# ADR 0030: Azure DevOps access and source roots

- Status: Accepted
- Date: 2026-12-05
- Issues: #1378, Feature #318; unblocks #1001
- Extends: [ADR 0005](0005-github-views-and-agent-harnesses.md) (GitHub through `gh`, no stored token)
- Relates to: [ADR 0008](0008-remote-machines-over-ssh.md) (no stored secret, `reposDir` per machine), [ADR 0029](0029-multi-repo-task-spaces-and-repository-groups.md) (`repoGroups[]`, `tasksDir`)

## Context

Azure DevOps is known to poimen in two places only: `poimen-core/src/remote.rs` parses an `origin` URL into `Remote::AzureDevOps { organization, project }` (hosts `dev.azure.com`, `ssh.dev.azure.com`, the legacy `<org>.visualstudio.com`, percent-decoded names), and space templates match on it (#445). There is no client, no repository list, no pull request or work item view, and no place to say "this directory holds the repositories of that organization".

Feature #318 wants that: a directory is mapped to a remote organization (a GitHub owner or an Azure DevOps project); through the mapping poimen knows provider and organization below it, lists the organization's repositories, clones missing ones and shows pull requests and work items. Its open decisions (access, where mappings live, clone mechanism, mapping versus `origin`) block every Azure DevOps PBI. This ADR decides them. It is Accepted at once (owner decision of 2026-11-26).

ADR 0005 settled GitHub: all access through `gh`, started with an argv and the login-shell `PATH`, no token and no OAuth in poimen, one shared client (`poimen-core/src/github.rs`) with a cache and one error state for a missing or logged-out CLI. ADR 0008 keeps the rule that poimen holds no secret.

## Decision

### Access: the `az` CLI with the `azure-devops` extension

poimen reads Azure DevOps through `az` (`az devops`, `az repos`, `az boards`, and `az devops invoke` for REST resources the commands do not cover). It does not call the REST API itself.

- **Login stays with the user.** `az login` (or `az devops login` with a personal access token) is run by the user, like `gh auth login`. poimen runs no login, opens no browser flow and shows the command the user runs when a check fails.
- **No token in poimen.** poimen stores no token, reads none from its own settings and never puts one in argv, a URL or a log. A user who works with a personal access token sets `AZURE_DEVOPS_EXT_PAT` in the environment, which the extension reads itself; poimen passes its own environment through to `az` and nothing more. That is "a token from the environment" without poimen touching the value. Where a token would come from is therefore always the user's `az` login or the user's environment, never poimen (ADR 0008).
- **Prerequisites are detected, not installed.** `az` missing, the `azure-devops` extension missing and not logged in are three states of one error type (as `GhError::{GhMissing, NotLoggedIn}`), each with the command to fix it (`az extension add --name azure-devops`, `az login`). poimen installs neither.
- **No default organization or project in `az`'s configuration.** poimen never runs `az devops configure --defaults`, because that is global state of the user. Every call carries `--organization https://dev.azure.com/<org>` and, where needed, `--project <project>`.
- **Output is JSON** (`--output json`, `--only-show-errors`), parsed into poimen's own structs; the `az` table and tsv outputs are never parsed.

### URL shapes

- Organization URL: `https://dev.azure.com/<org>`. Project: `<org-url>/<project>`. Repository: `<org-url>/<project>/_git/<repo>`.
- Names in poimen are **decoded** (`FLEX Business`); a URL is built by percent-encoding each path segment (`FLEX%20Business`), never by string concatenation of a decoded name. One function does it, next to `remote.rs`, with a test per shape.
- The legacy host `<org>.visualstudio.com` and the ssh hosts are read as today and normalized to the `dev.azure.com/<org>` form for `--organization`. A mapping is entered as any of the HTTPS forms and stored as `dev.azure.com/<org>/<project>`.
- A project name is compared case-insensitively (`Remote::same`); the spelling of the mapping is kept for display and for the clone URL.

### The provider client

A second client, `poimen-core/src/azure_devops.rs`, has the same shape as `github.rs`:

- A `Runner` trait with `az(&self, args)`, `az_input` and `now`, a `SystemRunner` started with `gui_path::resolve_program("az", …)` and `child_path()`, a timeout, no shell, and a fake in tests. On Windows, `az` is `az.cmd`; the lookup honours `PATHEXT` as for `gh`.
- A cache of 30 seconds in memory (the CLI has no ETag), keyed by the argv without secrets.
- An error enum `AzError` with `AzMissing`, `ExtensionMissing`, `NotLoggedIn`, `Offline`, `NotFound`, `Other { message }`; the views show it as one state.
- Feature code lives in its own files next to the GitHub ones, as `github_pulls.rs`, `github_issues.rs` and `github_branches.rs` do (`azure_pulls.rs` for pull requests and the pull request of a branch, `azure_work_items.rs`, `azure_repos.rs`); the pull request creation of `pull_request.rs` dispatches on the provider of the repository (`Remote`) and calls `az repos pr create` for Azure DevOps (#1001). The frontend gets the same neutral shapes where the data is the same (a pull request has a number, title, state, draft, URL and checks) and a provider field where it is not.
- The client is read-only except for what the agent does in its terminal and the pull request creation of #1001. No editing of work items or votes from the UI.

### Source roots: where mappings live

- A **source root** (the UI name, decided 2026-11-07) is an entry of `sourceRoots[]` in the **user config** (`~/.config/poimen/config.json`): `{ path, provider: "github" | "azure-devops", url }`. It is not in `.poimen/config.json`, because a mapping spans repositories and a project file must not name a directory of one user's machine. It applies per machine like `reposDir` (ADR 0008): a remote machine has its own list.
- `path` is a directory (a leading `~` is the home, as `tasksDir`). `url` is `https://github.com/<owner>` or `https://dev.azure.com/<org>/<project>`. The parser lives with the other settings parsers, rejects an unknown provider, a URL that does not match its provider, a relative path and two roots with the same path, and has a test per URL shape (GitHub owner, `dev.azure.com/<org>/<project>`, a percent-encoded project name).
- **The longest matching path wins.** Matching is by path segments, not by string prefix (`/src/rwe` does not match `/src/rwe2`), with the case rules of the file system of the platform.
- `repoGroups[]` and `tasksDir` of ADR 0029 are independent: a source root says where repositories of one organization live; a group says which repositories go into one task.

### Source root versus `origin`

For an existing clone, **`origin` wins**: `Remote` parsed from `origin` is the truth for provider, organization, project and repository, whatever root the directory is below. The root only fills in what is missing: a directory that is not a git repository (a parent folder), a repository that is not cloned yet, a clone without `origin`. When `origin` and the root disagree (a clone of another organization below a root), poimen uses `origin` and shows the difference as a note on the directory; it never rewrites the remote or moves the clone.

### Repository list and clone

- The repository list of a root comes from `gh repo list <owner>` (GitHub, paged, archived ones marked) and `az repos list --organization … --project …` (Azure DevOps). It is a read; nothing is cloned by listing.
- **Clone mechanism per provider.** GitHub: `gh repo clone <owner>/<repo>` (ADR 0008 and 0005). Azure DevOps: `git clone <remoteUrl>`, where the URL is the `remoteUrl` the repository list returned (HTTPS, encoded). poimen does not read the credential: git's own credential helper (Git Credential Manager, or the extension's PAT through the helper) answers. A clone that fails for authentication shows git's message and the hint to run `az login` or to set up the credential helper; poimen does not retry with a token in the URL.
- **Target is `<source root path>/<repo>`.** The clone never goes into an existing directory: if the target exists and is not a clone of that repository (`origin` compared with `Remote::same` and the repository name), poimen stops and reports the path (as ADR 0008). On success the directory opens as a space. A repository name that is not a safe directory name is made safe the way `multi_task::folder_name` does and the result is shown before the clone.
- `repo.ensure` of ADR 0029 uses the same rule: a repository below a source root is found or cloned there; for a repository with no root it keeps `reposDir`.

### Consequences for the PBIs of #318

#318 is split, after this ADR is merged, into: (1) source roots in the settings (`sourceRoots[]`, parser, resolution of a directory, the explorer badge, "Define as source root"); (2) repository list and clone for GitHub and Azure DevOps, per root; (3) the Azure DevOps client with pull requests (with policies and checks, reviewer votes) and work items (tree, current iteration); (4) the organization view of a root that is not a repository itself, and "Fetch all" per root. #1001 (Azure DevOps pull request creation) is refined against the client of this ADR and stays blocked until the client exists.

## Alternatives considered

- **REST with a personal access token.** Needs a token source: a setting (poimen would store a secret, against ADR 0008), the environment (poimen would read and forward a secret and hold it in memory and logs' reach), or a prompt (a new UI for credentials). It also needs an HTTP client with paging, retries and proxy handling that `az` already has. Rejected; a PAT user still works, because the extension reads `AZURE_DEVOPS_EXT_PAT` itself.
- **`az` for some calls and REST for others.** Two failure modes and two auth paths for one provider. Rejected; `az devops invoke` covers the REST resources the commands miss, with the same login.
- **Mappings in `.poimen/config.json`.** The file is per repository and checked in; a root is a directory of one machine and exists before any repository. Rejected.
- **Clone Azure DevOps with `az repos`.** The CLI has no clone command; `git clone` of the `remoteUrl` is what it would do. Rejected as a non-option.
- **The mapping wins over `origin`.** Would misreport a clone that was moved or forked, and would make a wrong root change what pull requests the user sees. Rejected; `origin` is what git pushes to.
- **A neutral provider trait now.** One interface over `gh` and `az` before the second client exists would be shaped by guesses. Deferred: the two clients share neutral result shapes where the data is the same, and a trait follows when a third provider asks for it. GitLab and Bitbucket stay out of scope.

## Consequences

- poimen needs `az` with the `azure-devops` extension next to `gh` for Azure DevOps features; without them everything else works and the views show the state with the fix command.
- Azure DevOps answers are cached 30 s without revalidation; a refresh is a user action.
- A new settings key (`sourceRoots[]`) joins the user config and its import and export; it is machine-local like `reposDir`.
- The Azure DevOps PBIs can start after this ADR. Open points for the pull request: whether `az` startup time (a Python process per call, often over a second) needs a longer cache or batching for the pull request list; whether the `visualstudio.com` legacy form must be accepted in the mapping input or only normalized from `origin`.
