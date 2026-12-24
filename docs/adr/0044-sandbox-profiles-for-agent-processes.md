# ADR 0044: Sandbox profiles for agent processes

- Status: Accepted (owner decision 2026-12-18); amended 2026-12-18: `srt` is downloaded on setup, not shipped in the packages; amended for #2165: the proxy of the sandbox-runtime library inside poimen's own `srt` entry replaces `srt proxy` (owner decision 2026-12-18); amended for #2373: the proxy terminates TLS for the hosts of the secrets the user names, nothing else (owner decision 2026-12-20); amended 2026-12-23: a sandboxed process has its own restricted way to poimen-server (owner decision 2026-12-23)
- Date: 2026-12-18
- Issues: #2159, #2160, #2162, #2203, #2373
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
- The release builds `srt` as a single binary with `bun build --compile` and publishes it as a separate asset per platform, covered by `SHA256SUMS` and the attestation, so no Node is needed on any machine.
  It is not in the packages or the `poimen-server` archive: each binary carries the Bun runtime (about 50 MB compressed), which would double every package for a feature that is off by default (owner decision 2026-12-18).
  The setup action "Set up sandbox" (in the setting, in `poimen doctor` and per remote machine) uses an `srt` on PATH whose version matches the pinned one, and otherwise downloads the asset of the running poimen version, checks it against `SHA256SUMS` and keeps it in poimen's data directory.
  The version is pinned and updated by Renovate like other dependencies.
- macOS: Seatbelt. Linux: bubblewrap, `socat` and `ripgrep` (all three needed; `poimen doctor` checks them).
- Linux runs with `allowAllUnixSockets: true`: seccomp cannot filter sockets by path, and poimen needs its own socket inside.
  Sockets that start or steer programs outside (Docker, Podman, ssh-agent, the session bus, systemd, tmux, X11) and the directory of poimen's own sockets are hidden with `denyRead`.
  This also skips the seccomp layer, which fails under Ubuntu's AppArmor user namespace restriction; bubblewrap itself is covered by Ubuntu's `bwrap-userns-restrict` profile, so no system change is needed.
- Network goes through the sandbox-runtime library's own proxy, inside poimen's `srt` binary: its entry (`scripts/srt/entry.mjs`) is the command line of `srt` with a callback the library asks about every host no rule allows.
  The callback allows the user's hosts (`worktree` only, read anew for each request), refuses the rest and reports each refused host to the `poimen-server` process that started it (the server, or `sandbox-run` in a terminal), which writes it as a run event (`sandbox.denied`, profile `sandbox@1`), shown in the Runs view.
  TLS is terminated for the hosts of the user's secrets only (amendment for #2373, owner decision 2026-12-20), so that the proxy can set a credential into their HTTPS requests (#2179).
  `srt` terminates every allowed host it does not exclude, so the settings list every other allowed host in `network.tlsTerminate.excludeDomains`, and poimen's entry adds a host the user allows while the sandbox runs; those stay tunnelled, and the client inside sees the host's own certificate.
  An allowed wildcard wider than a secret's host (`*.example.com` for `api.example.com`) is excluded with it: tunnelled is the side that intercepts nothing it should not.
  `srt`'s CA is ephemeral and trusted inside the sandbox only, through the trust variables it sets for the sandboxed process; it is never added to a store of the machine.
  Without secrets, or when no allowed host is one of theirs, nothing is terminated and there is no CA.
  Neither `srt proxy` with an external decider nor a proxy of poimen-server is used (amendment for #2165, owner decision 2026-12-18): `srt proxy` refuses every `CONNECT` it cannot terminate, and an own proxy is security code of ours on the path of everything a sandbox sends.
  The risk: the library API is not documented as stable; the version is pinned, and a test of the entry in a real sandbox catches a break on upgrade.
  An `srt` of the pinned version from elsewhere (npm) restricts the same and reports no refused hosts; it also terminates a host the user allows while the sandbox runs.
  Filesystem denials stay plain errors in the terminal on Linux; on macOS `srt` has a violation log, whether poimen can read it from the compiled binary is checked on the macOS run.

- `srt` sits behind one narrow interface in poimen-server ("start this argv with profile X, report denials"); profiles, settings and the UI know nothing of `srt`, so the engine can be replaced (Landlock, Seatbelt, containers) without touching them.

### The way to poimen-server

- Each sandboxed start gets a socket of its own, opened by poimen-server for `sandbox-run` or for a run it starts itself, and closed at its end.
  The server's socket and those of the terminals are out of reach.
  The server knows a request from this socket as one of that sandbox; no value in the request says so.
- The server holds one closed list of requests for it, as for a device (ADR 0037): reading, reports for the own terminal, questions to the user, the safe outputs of its own run; every other method, also a new one, is refused.
  Answers to questions, settings, trust, schedules, scripts, layouts and the marks of the sandbox are not on it.
- What a sandboxed process starts runs under the profile of its starter or a stricter one, with its harness, in its own worktree or in a worktree poimen made for it in the same repository.
  The server starts the sandbox itself; command and variables act inside only.
- A sandboxed process types into, prompts and closes only terminals started this way, also not with the user's confirmation: text from inside would act outside.
  It can therefore not steer an agent the user started, and an agent of another harness is started by the user.
- The rules hold in the server, not in `poimen mcp`, which runs inside the sandbox.

### Profiles

| Profile    | Write                                                                                                         | Network                                                                |
| ---------- | ------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| `none`     | as today                                                                                                      | as today                                                               |
| `worktree` | the worktree, temp, the account config dir (ADR 0031), `AGENT_EVENTS_DIR`, package caches (cargo, npm, NuGet) | harness API, git host of the repository, package registries, user list |
| `offline`  | as `worktree`                                                                                                 | harness API only                                                       |

- Every profile except `none` denies reading `~/.ssh`, `~/.aws` and `~/.gnupg`, and the 1Password CLI (`op` on the search path, `~/.config/op`, `~/.op`) and `~/.1password`, where its SSH agent's socket lies (#2179).
- `gh` and git over HTTPS keep their credentials; the sandbox protects the machine, not against data leaving through an allowed host.
- `sccache`: the `worktree` profile first tries to allow its cache directory and its local server port (untested); where that fails, the server unsets `RUSTC_WRAPPER` for the sandboxed process.
- Secrets from 1Password reach a sandboxed agent only through the credential injection of `srt`: poimen-server resolves them with `op` outside the sandbox (in WSL without a Linux `op`, with the Windows `op.exe`, #2374), and the proxy sets them into requests to their hosts (#2179); `op` and the 1Password SSH agent are not reachable inside.
- A secret is named in `sandbox.secrets` of the user's `config.json` only: an `op://vault/item/field` reference, the hosts it is for (no port) and the environment variable the agent's tools read. The project file and the frontmatter of an agent script cannot name one; a value there is refused with an error naming the field (owner decision 2026-12-20). A secret's host is terminated only where the profile allows it; naming a secret allows no host.
- Open decision: commit signing in a sandbox profile. The agent cannot reach a signing agent such as `op-ssh-sign`, so signed commits fail inside; not decided is whether signing moves out of the sandbox, a signing socket is let in, or sandboxed commits stay unsigned.
- The user adds own hosts (a GitHub Enterprise Server, an Artifactory) in the settings; they apply to `worktree`.

### Where a profile is chosen

- The user's default in the settings, `none` in 1.0.
- A task mode (`tasks.modes[]`) and the frontmatter of an agent script (`sandbox:`) name a profile.
- The project file may only tighten a profile (`none` → `worktree` → `offline`), never loosen it, as with trust.

### Platforms in 1.0

- Linux and macOS, experimental (ADR 0043).
- Windows follows 1.0 through WSL2 (Feature #2175): poimen-server in a WSL distribution is a Linux machine (ADR 0035), and the profiles there also hide `/mnt`, `/run/WSL` and `WSL_INTEROP`, so a sandboxed agent cannot start Windows programs while interop stays on for the user's own shells (1Password). Native Windows waits until `srt` leaves alpha there; on native Windows the setting is shown as unavailable.

## Consequences

- An agent with `worktree` cannot damage files outside its worktree or reach hosts off the list; a build that needs a new host fails until the user adds it, and the Runs view says which host.
- poimen builds and publishes one more binary per platform; the first use of a profile other than `none` on a machine needs a download, or a matching `srt` on PATH.
- Tools that need a socket or a port outside the profile (Docker, an ssh-agent push, a local database) do not work in `worktree`; the user picks `none` for such a mode.
- Native Windows needs more than wrapping, which is why WSL comes first:
  - `srt` runs the process under a separate `srt-sandbox` account after a one-time elevated `srt windows-install` (one UAC prompt).
  - poimen's named pipe admits only SYSTEM and its owner, so its DACL must also admit the sandbox account.
  - Tools on the Windows TLS stack (Schannel) fail inside: `cargo`, `dotnet restore`/NuGet, PowerShell web calls, `winget`.
  - The account config dirs under the user's profile need read and write grants.
  - ConPTY under another account is untested.
- The plugin sandbox of ADR 0007 stays as it is; this sandbox is for processes, that one for app extensions.

## Alternatives

- **The Rust crate `sandbox-runtime`**: no Node needed, but a one-person port with no change since January; not fit for a security boundary.
- **An own engine in poimen-server**: Landlock (Linux, kernel ≥ 5.13, crate `landlock`), Seatbelt profiles (macOS) and an own proxy with a domain allowlist. No bubblewrap, no user namespaces, no Bun or Node; but more work, Landlock filters TCP ports and not domains, and the security code is ours to keep. Kept open through the narrow interface above.
- **`crabpot`** (Rust rewrite of `srt`, started 2026-10): too young for a security boundary.
- **firejail, nsjail, minijail**: Linux only; firejail runs setuid root and has had several vulnerabilities.
- **Native Windows with `srt` instead of WSL**: alpha, a separate account with firewall filters (an IT approval on managed machines), a wider named pipe ACL, and tools on Schannel (`cargo`, NuGet) fail inside.
- **`srt` from npm on each machine**: needs Node on every machine and resolves its dependencies at install time; an `srt` from npm on PATH is still used when its version matches.
- **`srt` in every package and server archive**: works offline from the start, but adds about 50 MB compressed to each package and needs JIT entitlements inside the signed macOS app.
- **Only the harnesses' own sandboxes** (Claude Code sandboxed Bash, Copilot CLI `/sandbox`): differ per harness, do not cover MCP servers and hooks the same way, and poimen cannot report what they block.
- **Containers or VMs for every agent**: strongest isolation, but images, startup time and setup per repository; kept for unattended runs after 1.0.
- **The server's own socket inside, with the rules in `poimen mcp`**: any process inside can speak the protocol itself.
- **A question to the user for a write outside**: one click would let text from the sandbox act with all rights; the boundary would depend on reading each prompt.
- **Seccomp with path-based socket rules on Linux**: not possible; seccomp sees no paths.
