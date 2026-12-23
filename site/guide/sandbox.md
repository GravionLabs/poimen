---
title: Agent sandbox
---

> **Experimental.** Sandbox profiles are in poimen 0.74.0 and later. An earlier version does not offer them all, and an agent there may run with all your rights. In 1.0 the sandbox is experimental: it carries none of the 1.0 compatibility promises, and its behavior may still change.

An agent runs with your rights. Every `npm install`, build script, MCP server and hook it starts can write anywhere you can and reach any host. The permission prompts of a harness see the tool call, not what the started process does. A sandbox profile limits the agent process and everything it starts. It is meant for Claude Code and Copilot CLI, on your computer and on [remote machines](/guide/remote-machines), on Linux and macOS. It has been tried on Linux; **macOS is untested** so far, so what this page says about macOS may not hold there.

## The profiles

| Profile    | What the agent may write                                                                                                       | Hosts it may reach                                                            |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| `none`     | Everything you can. This is the default                                                                                        | All                                                                           |
| `worktree` | The worktree, temporary files, the folder of its [account](/guide/accounts-and-limits), its agent events and the package caches (cargo, npm, NuGet) | The harness API, the repository's git host, package registries and your hosts |
| `offline`  | The same as `worktree`                                                                                                         | The harness API only                                                          |

`worktree` and `offline` also block reading `~/.ssh`, `~/.aws` and `~/.gnupg`. Other files stay readable.

## Choose a profile

There are three places:

- **Settings**: your default profile (**Default sandbox profile** under **Settings > Sandbox > Profiles**), `none` unless you change it.
- **A task mode** (`tasks.modes[]`, see [Tasks and schedules](/guide/settings#tasks-and-schedules)): `sandbox` set to `none`, `worktree` or `offline`.
- **An [agent script](/guide/scripts)**: `sandbox:` in its frontmatter, with the same values. A GitHub Agentic Workflow is not one: its `sandbox` key is gh-aw's and poimen does not read it (see [Triggered GitHub workflows](#triggered-github-workflows)).

A [project file](/guide/project-file) can only make a profile stricter (`none`, then `worktree`, then `offline`), never looser. The same holds for the `sandbox:` of a script that belongs to a repository; only a script of your own can loosen your default. An agent or command that a sandboxed agent starts is never looser than its starter (see [Agents that start agents](#agents-that-start-agents)). The tab head and the space card of a running agent show its profile.

**Settings > Sandbox > Profiles** also lists the task modes and agent scripts that set a profile, each with its source (your config, your script, a project file or a project script), and sets the profile of [triggered GitHub workflows](#triggered-github-workflows). For an agent on a [remote machine](/guide/remote-machines), the app passes this computer's default and hosts; scripts and schedules the machine's server starts on its own use that machine's settings file.

poimen starts a sandboxed agent by typing `"$POIMEN_SERVER" sandbox-run … -- <command>` into its terminal, so it needs a POSIX shell (bash, zsh, fish). A terminal opened before an update of poimen has no `POIMEN_SERVER`: the line fails and the agent does not start. Open a new terminal. A sandboxed agent is not [hibernated](/guide/agents), and after a restart of the machine its terminal stays read-only history.

Which one for which mode:

| The mode                                                             | Profile    |
| -------------------------------------------------------------------- | ---------- |
| Implements an issue: edits, installs packages, builds, tests, pushes | `worktree` |
| Reads or reviews code and needs nothing but the model                | `offline`  |
| Needs Docker, a local database or a push over SSH                    | `none`     |

In `offline` the agent cannot fetch, push, call `gh` or download a package.

## Agents that start agents

A sandboxed agent can use poimen's tools, with limits the poimen server enforces:

- It reads as before: spaces, terminals, runs and what a terminal shows.
- What it starts (`start_agent`, `start_shell`) runs in a sandbox at least as strict as its own, in its own worktree or in a new worktree poimen makes for it in the same repository. An existing worktree of yours, another repository or an agent of another harness is refused: start those yourself.
- It can prompt, type into and stop only what it started this way. It cannot reach your other terminals and agents, and poimen does not ask you about it.
- It cannot change settings, answer poimen's questions or make a space for another project.

An agent that was started before an update to this version keeps its old access until it ends. Restart sandboxed agents after the update.

## Triggered GitHub workflows

A [GitHub Agentic Workflow](/guide/agentic-workflows#schedules-and-github-events) that poimen starts on a schedule or on a GitHub event runs in `worktree` by default. The [Scripts tab](/guide/scripts#the-scripts-tab) shows the profile on a scheduled workflow. To change it for one workflow, name it under `triggers.workflowSandbox` in your [settings file](/guide/settings): repository folder, then workflow path, then the profile.

```json
{
  "triggers": {
    "workflowSandbox": {
      "/home/me/code/app": { ".github/workflows/triage.md": "offline" }
    }
  }
}
```

Where the profile cannot be used (no `srt`, a missing dependency, Windows), the run's terminal says why, the run fails and the agent does not start.

After a restart of the machine, the terminal of a sandboxed run stays read-only history: poimen does not resume its agent session, so nothing of the run starts again outside the sandbox.

## Your own hosts

Add the hosts your work needs, for example a GitHub Enterprise Server or an Artifactory: with **Allow this host** on a refused one, or under **Settings > Sandbox > Hosts** (`sandbox.hosts`), one entry at a time, on the machine the agent runs on. That page also lists the hosts refused recently, and marks an entry of the list that is not a valid host with the reason: remove it, or every write of the sandbox settings fails.

```json
{ "sandbox": { "hosts": ["git.example.com", "*.artifactory.example.com"] } }
```

An entry is a host name with at least one dot; `*.example.com` covers the hosts below a domain (at least two labels, so not `*.com`), and `:port` (`git.example.com:8443`) limits an entry to that port. IP addresses, `localhost` and names with `_` are no entries, so **Allow this host** refuses them. The button adds exactly the refused host and is not offered for a host that is no entry. The list applies to `worktree`, not to `offline`. Earlier versions let the button add dotless names, IP addresses and names with `_`: such a host is refused again, and the next settings save removes it, because the list takes host names only (`srt` refuses all of its settings over a dotless one).

## Refused hosts

When the sandbox refuses a host, you get a run named **Sandbox: …** with one event per host and port (the profile is part of it). The Runs view shows it with **Allow this host**, which adds the host to your list on the machine of the run. The Flow tab of the pane shows the same list over the graph. An `offline` run has no button: that profile reaches the harness API only. The next request passes, without a restart of the agent.

The refused hosts are reported by the `srt` of poimen: its proxy decides every request of the sandbox. A proxy of your own (`HTTPS_PROXY`) is used behind it, except for the hosts of `NO_PROXY`. A name never leads to your computer itself, and your list takes no address of a local service. An `srt` you installed with npm restricts the same, but reports no refused hosts.

<Screenshot src="run-events-dark.png" light="run-events-light.png" alt="The Events tab of a run, listing each event with its time, task, step and result" caption="The events of a run (demo data, without a refused host)." />

## What the sandbox does not cover

The sandbox protects your machine. It does not stop data from leaving through a host the agent may reach.

- **Credentials for allowed hosts**: `gh` and git over HTTPS keep their credentials. In `worktree` the agent can do on your git host what those credentials allow.
- **Reading**: apart from the three folders above, the agent can read what you can read.
- **Package caches**: the agent can change them, and your builds outside the sandbox use the same caches.
- **Docker**: its socket is hidden, so containers do not work in a profile.
- **ssh-agent**: its socket is hidden and `~/.ssh` is not readable, so git over SSH does not work. Use HTTPS remotes.
- **Git in the app**: in a worktree a sandboxed agent worked in, git calls of poimen run no hooks, also not for a commit from the Changes tab. In your other checkouts of that repository, only a commit and a push from poimen run them. A repository the agent created itself shows no branch and no changes in poimen; clone it to a folder of your own to work with it. Changes inside a submodule are not shown, and fetch, pull and push leave submodules out. When an agent added a file to the git directory that does not belong there, poimen removes it once the agent ended and says so in the events of the run and in the terminal.
- **Cleaning up**: poimen does not run the `teardown` of the project or the `cleanup` command of a task mode for a worktree a sandboxed agent worked in, because the agent could change the files they use. The worktree stays and says why: run the command yourself, then remove the worktree. For a [multi-repo task](/guide/multi-repo) the dialog offers to remove it without the teardown. poimen also makes no worktree through a link such an agent could have made, for example a `.worktrees` folder that is a link in a checkout it works in.
- **Commit signing**: not solved yet. The agent cannot reach a signing agent such as `op-ssh-sign`.
- **Other sockets on Linux**: Docker, Podman, the SSH agent, the session bus (D-Bus), systemd, tmux, X11 and the sockets of poimen are hidden; other local Unix sockets stay reachable. Without the session bus, programs inside cannot read the desktop keyring: if `gh` keeps its token there, it is not signed in inside a sandbox.
- **1Password inside**: `op` and the 1Password SSH agent are not reachable from the sandbox. To give an agent a secret, name it in [Secrets from 1Password](#secrets-from-1password).
- **Plugins**: they have their own sandbox, which this setting does not change.

## Secrets from 1Password

A sandboxed agent can use a credential from 1Password without seeing it. Name it in `sandbox.secrets` of your own `config.json`, on the machine the agent runs on:

```json
{
  "sandbox": {
    "hosts": ["api.example.com"],
    "secrets": [
      { "reference": "op://Work/api/token", "hosts": ["api.example.com"], "env": "EXAMPLE_TOKEN" }
    ]
  }
}
```

- `reference` is `op://vault/item/field` (or `op://vault/item/section/field`), `hosts` are the hosts the secret is for, without a port, and `env` is the variable your tools read it from.
- At the start of the agent, poimen reads the value with the 1Password CLI `op`, outside the sandbox (in WSL without a Linux `op`, with the Windows `op.exe`). The command inside gets a placeholder in `env`; the proxy of the sandbox puts the value into the requests to those hosts. For them it decrypts and re-encrypts the HTTPS traffic; every other host stays untouched.
- Naming a secret allows no host: its hosts must be ones the profile reaches, so add them to `sandbox.hosts`. A secret none of whose hosts the profile reaches, as in `offline`, is not read, and the terminal says so.
- A secret that cannot be read stops the start with its reference and the cause.
- A project file and an agent script cannot name secrets.

## Set up `srt`

The sandbox runs on `srt` ([Anthropic's sandbox runtime](https://github.com/anthropic-experimental/sandbox-runtime)). The packages of poimen do not include it. Set it up once per machine.

In the app, **Settings > Sandbox > Setup** lists the steps for this computer, which are the checks of `poimen doctor`: on Linux the [packages](#linux-dependencies), then `srt`, then a test run that needs [user namespaces](#user-namespaces); on macOS only `srt`. A step that is missing shows the command that fixes it, with **Copy**; run it yourself, then choose **Check again**. The `srt` step offers **Set up sandbox** when `srt` is missing and **Update sandbox** when it has another version.

The page also shows for each connected [remote machine](/guide/remote-machines) whether `srt` is set up, with the same two buttons. For a remote machine the app downloads and checks the archive on your computer, shows the commands it is going to run and copies it over SSH after you confirm. The remote machine needs no internet.

<Screenshot src="settings-sandbox-dark.png" light="settings-sandbox-light.png" alt="Settings, Sandbox, Setup: the numbered steps of this computer with a command to copy for the missing package, and the srt state of each remote machine" caption="Settings > Sandbox > Setup: the steps of this computer and srt per remote machine (demo data)." />

In a terminal:

```sh
poimen sandbox setup
```

poimen uses the `srt` it already downloaded, or an `srt` on your `PATH` with exactly the version this poimen expects. Otherwise it downloads `srt-<platform>.tar.gz` from the release of your poimen version, checks it against the release's `SHA256SUMS` before unpacking and keeps it in `~/.local/share/poimen/srt/` (below `XDG_DATA_HOME` when that is set). Older versions there are removed. The Linux builds need glibc; on a musl system install `@anthropic-ai/sandbox-runtime` with npm in the expected version, which `poimen doctor` names.

## Linux dependencies

On Linux the sandbox needs `bubblewrap` (0.5 or later), `socat` and `ripgrep`. Install all three:

```sh
sudo apt install bubblewrap socat ripgrep      # Debian, Ubuntu
sudo dnf install bubblewrap socat ripgrep      # Fedora
sudo pacman -S bubblewrap socat ripgrep        # Arch
```

No Node is needed. macOS needs none of the three. `poimen doctor` checks the dependencies and names the install command for what is missing.

## User namespaces

The last step of **Settings > Sandbox > Setup** (`sandbox-userns` in `poimen doctor`) runs `true` once inside the sandbox, after the dependencies and `srt` are there. It shows whether this system lets the sandbox start at all.

On Linux the sandbox is built with `bubblewrap`, which needs unprivileged user namespaces: they let a program without root set up its own isolated view of the system. A kernel setting or security policy that forbids them makes the test run fail, and a sandboxed agent does not start.

Some distributions restrict them, for example Ubuntu 23.10 and later through AppArmor (`kernel.apparmor_restrict_unprivileged_userns`). Containers and hardened systems may do so too.

poimen does not change this policy and offers no command for it: loosening it affects the security of the whole system. Look up how your distribution allows user namespaces for `bubblewrap`, or ask your administrator, then choose **Check again**.

## Windows

The sandbox does not run on Windows itself, and **Settings > Sandbox > Setup** says so there. From the Windows app you can sandbox agents in a WSL 2 distribution, which poimen treats as a Linux machine and where the profiles also hide the Windows drives and interop: see [Agent sandbox on Windows through WSL](/guide/sandbox-wsl). A sandbox on native Windows comes later.

## When something goes wrong

| What you see                                       | What to do                                                                                                        |
| -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| The agent does not start and names a missing piece | Install it (see [Linux dependencies](#linux-dependencies)). poimen does not start the agent unsandboxed instead   |
| A build or install fails to reach a host           | Look for the refused host in the Runs view and allow it                                                           |
| Writing a file outside the worktree fails          | That is the profile. Work inside the worktree, or use `none` for this mode                                        |
| Docker or a local database is not reachable        | Use `none` for this mode                                                                                          |
| `git push` fails over SSH                          | Switch the remote to HTTPS                                                                                        |
| A Rust build is slow because `sccache` is not used | In a profile the build runs without `sccache`: poimen empties `RUSTC_WRAPPER`, because the cache is not reachable |
