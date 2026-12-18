# ADR 0044: Sandbox profiles for agent processes

- Status: Proposed
- Date: 2026-12-18
- Issues: #2159, #2160
- Supersedes: [ADR 0040](0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) in part: "There is no sandbox" under Trust, and "a sandbox is the job of plugins" under Alternatives
- Builds on: [ADR 0031](0031-accounts-per-agent-provider.md) (account config dirs), [ADR 0007](0007-plugin-system-with-sandboxed-worker-and-view-contexts.md) (plugins keep their own sandbox)

## Context

Agents and scripts started by poimen run with the full rights of the user.
Every `npm install`, build script, MCP server and hook an agent starts can write anywhere and reach any host.
The permission prompts of a harness see the tool call, not what the started process does.
poimen-server starts every agent in a PTY itself, so it can wrap the command of any harness, on remote machines too.

The spike #2160 (findings on #2159) ran a Claude Code agent under `srt` (`@anthropic-ai/sandbox-runtime` 0.0.83) on Ubuntu 26.04.
The Bash tool, the poimen MCP tools over `POIMEN_SOCKET`, the hooks, `AGENT_EVENTS_DIR` and `cargo test` worked.
Writing to the home directory, reading `~/.ssh` and hosts off the allowlist were blocked.
`sccache` as `RUSTC_WRAPPER` did not work.
The Rust crate `sandbox-runtime` 0.1.1 is a one-person port, last changed 2026-01-23; `srt` is maintained and also supports Windows (alpha).

## Decision

### Mechanism

- poimen-server wraps the command of an agent process with `srt` when the resolved profile is not `none`; the wrapped process and all its children are sandboxed.
- poimen ships `srt` as a single binary built with `bun build --compile`, released with poimen like the `poimen-relay` binaries, so no Node is needed on any machine.
  The version is pinned and updated by Renovate like other dependencies.
- macOS: Seatbelt. Linux: bubblewrap, `socat` and `ripgrep` (all three needed; `poimen doctor` checks them).
- Linux runs with `allowAllUnixSockets: true`: seccomp cannot filter sockets by path, and poimen needs its own socket inside.
  Single sockets (Docker, ssh-agent) are hidden with `denyRead`.
  This also skips the seccomp layer, which fails under Ubuntu's AppArmor user namespace restriction; bubblewrap itself is covered by Ubuntu's `bwrap-userns-restrict` profile, so no system change is needed.
- Network goes through `srt proxy` with poimen-server as the external decider: the server applies the profile's allowlist and writes every denied host as a run event, shown in the Runs view.
  Filesystem denials stay plain errors in the terminal on Linux; on macOS `srt` has a violation log, whether poimen can read it from the compiled binary is checked on the macOS run.

### Profiles

| Profile    | Write                                                                                                         | Network                                                                |
| ---------- | ------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| `none`     | as today                                                                                                      | as today                                                               |
| `worktree` | the worktree, temp, the account config dir (ADR 0031), `AGENT_EVENTS_DIR`, package caches (cargo, npm, NuGet) | harness API, git host of the repository, package registries, user list |
| `offline`  | as `worktree`                                                                                                 | harness API only                                                       |

- Every profile except `none` denies reading `~/.ssh`, `~/.aws` and `~/.gnupg`.
- `gh` and git over HTTPS keep their credentials; the sandbox protects the machine, not against data leaving through an allowed host.
- `sccache`: the `worktree` profile first tries to allow its cache directory and its local server port (untested); where that fails, the server unsets `RUSTC_WRAPPER` for the sandboxed process.
- The user adds own hosts (a GitHub Enterprise Server, an Artifactory) in the settings; they apply to `worktree`.

### Where a profile is chosen

- The user's default in the settings, `none` in 1.0.
- A task mode (`tasks.modes[]`) and the frontmatter of an agent script (`sandbox:`) name a profile.
- The project file may only tighten a profile (`none` → `worktree` → `offline`), never loosen it, as with trust.

### Platforms in 1.0

- Linux and macOS, experimental (ADR 0043).
- Windows follows 1.0 (see Consequences); on Windows the setting is shown as unavailable.

## Consequences

- An agent with `worktree` cannot damage files outside its worktree or reach hosts off the list; a build that needs a new host fails until the user adds it, and the Runs view says which host.
- poimen ships and updates one more binary per platform.
- Tools that need a socket or a port outside the profile (Docker, an ssh-agent push, a local database) do not work in `worktree`; the user picks `none` for such a mode.
- Windows needs more than wrapping, so it comes after 1.0:
  - `srt` runs the process under a separate `srt-sandbox` account after a one-time elevated `srt windows-install` (one UAC prompt).
  - poimen's named pipe admits only SYSTEM and its owner, so its DACL must also admit the sandbox account.
  - Tools on the Windows TLS stack (Schannel) fail inside: `cargo`, `dotnet restore`/NuGet, PowerShell web calls, `winget`.
  - The account config dirs under the user's profile need read and write grants.
  - ConPTY under another account is untested.
- The plugin sandbox of ADR 0007 stays as it is; this sandbox is for processes, that one for app extensions.

## Alternatives

- **The Rust crate `sandbox-runtime`**: no Node needed, but a one-person port with no change since January; not fit for a security boundary.
- **`srt` from npm on each machine**: needs Node on every remote machine and a second install step.
- **Only the harnesses' own sandboxes** (Claude Code sandboxed Bash, Copilot CLI `/sandbox`): differ per harness, do not cover MCP servers and hooks the same way, and poimen cannot report what they block.
- **Containers or VMs for every agent**: strongest isolation, but images, startup time and setup per repository; kept for unattended runs after 1.0.
- **Seccomp with path-based socket rules on Linux**: not possible; seccomp sees no paths.
