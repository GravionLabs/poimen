# Agent sandbox

Read before you touch the sandbox profiles, the `srt` settings or what starts under them (`poimen-server/src/sandbox.rs`).

- `srt` starts bubblewrap with `--new-session`, so sandboxed processes have no controlling terminal: no SIGWINCH from the kernel (the pty host sends it), no `/dev/tty`, and Ctrl-C in cooked mode ends the whole sandbox.
- `srt` leaves a write path that does not exist out of the sandbox, so the server creates the directories the agent owns first.
- `srt` sets `TMPDIR` to `/tmp/claude` inside.
- On Linux the sandbox has its own network namespace, so an sccache server of the host is out of reach; `RUSTC_WRAPPER` is emptied.
- A repository names programs in its configuration, and git outside the sandbox runs them.
  So each start records what it may write (`sandbox_roots`, kept until the worktree is gone), and poimen's git (`git_command`) opens a repository there only through a git directory whose `config` the profile denied from the first start on; a repository made inside a sandbox shows no git state.
  In a sandboxed worktree poimen's git runs no hooks, also not for a commit from the Changes tab: a hook usually starts files of the worktree.
- git takes `GIT_COMMON_DIR` for the configuration but still reads refs through a planted `commondir`, so the profile denies that file too.
  On Linux an absent one is not denied: `srt` would put an empty file there, on which every git of the user fails.
- A submodule has its own configuration and `.gitmodules` overrides `diff.ignoreSubmodules`, so only the flag `--ignore-submodules=dirty` keeps `status` and `diff` out; `git add` has no such flag, which is why staging uses `update-index`.
- A sandboxed process cannot delete a file outside its write paths: the server removes the event file of a triggered run.
- The poimen socket is reachable from inside, so the permissions of the session operations are what keeps a sandboxed agent from starting an unsandboxed one.
- poimen's `srt` (`scripts/srt/entry.mjs`) patches `SandboxManager.initialize` before it imports the stock command line, so arguments, signals and `--version` stay `srt`'s; `entry.test.mjs` fails when an upgrade breaks that.
- Another `srt` of the pinned version (npm, `PATH`) is still accepted: it restricts the same and writes no denials, which is why the channel is an environment variable it ignores and not an argument.
- The proxy lives in the `srt` process, so a server restart does not cut a sandbox off; only the reading of its denials is picked up again, from `denials-<terminal>.json`.
- An agent typed as `sandbox-run` is not started by the server: `sandbox-run` reads its denials and writes the run itself, so its `jsonl-file.pid` is that process.
- `srt` refuses its whole settings file over one bad `allowedDomains` entry (a dotless name, `*.com`), so the user's hosts pass `valid_host` on the way in.
  The entry reads `config.json` itself for each request, so it repeats the rules, and the Hosts page repeats them to say why an entry is refused; `scripts/srt/host-entries.json` keeps all three the same.
- On Linux without `allowAllUnixSockets`, `apply-seccomp` fails under Ubuntu's user namespace restriction.
- `srt` has no list of hosts to terminate, only `tlsTerminate.excludeDomains`: it terminates every allowed host not excluded, also one its callback allows, which is why the entry excludes a host the callback allows for the user.
  `excludeDomains` takes no `:port`, so an allowed `host:port` is excluded for every port.
- `tlsTerminate` needs Node or Bun 1.4 or later; on an older Bun `srt` refuses to start, so the Bun that compiles `srt` must not go below that.
- The terminated leg to the host ignores a parent proxy and checks the host's certificate with the system roots and `NODE_EXTRA_CA_CERTS` of the `srt` process.
- `srt` dials a loopback address only by a `.localhost` name with `127.0.0.1:<port>` allowed itself, both of which the user's hosts refuse, so the real TLS test renames its hosts in the settings after the engine wrote them.
  The client inside reaches a `.localhost` name through the proxy only with `--noproxy ''`: `srt` sets `NO_PROXY=localhost`.
- `srt` reads a masked secret's value from its own environment and gives the command a placeholder; a masked variable it does not have is skipped, and one it has without a mask entry reaches the command as it is.
  So `sandbox-run` sets a value only for a secret the settings mask.
- `srt` refuses its settings when an `injectHosts` entry is not allowed or is covered by `excludeDomains`, so a secret is masked for the terminated hosts it covers only; a secret with none (a wider wildcard allowed, or `offline`) is not read and the terminal says so.
- `op` runs with no input: an `op` without the app integration fails with its own message instead of waiting for a password in the agent's terminal.
- In WSL without a Linux `op`, `op.exe` reads the secrets from `sandbox-run`, outside the sandbox, so interop stays hidden inside.
  It runs with Windows' environment: an `OP_*` variable of the Linux shell reaches it only through `WSLENV`.
- On Linux every unix socket is reachable, so the 1Password app's and its SSH agent's are kept out by hiding the `op` program and its directories, not by socket rules.
- Through the terminating proxy, the test's echo host sees one connection without a request before the first request (measured on macOS); it skips such connections.
- A sandboxed process writes the event directory: the run file of the denials is created new (no link is followed) and stays open.
  A sandboxed process can also write a forged denial; "Allow this host" adds only the host it shows.
- The denial run names its terminal as `host["poimen.sandbox"]`: with `poimen.terminal` it would replace the agent's flow and keep the pane working.
- An agent start is typed into a shell, so the wrapping is a `sandbox-run` line in front of it (`poimen_core::sandbox_profile`), not a server method:
  it works for a typed command, a space's start command and a program terminal alike, and a shell or server that cannot run it starts nothing.
  The client resolves the profile (its own settings, also for a remote machine).
- A sandboxed terminal is neither hibernated nor revived: the resume types the bare harness command.
  A sandboxed process can report the end of its own sandbox over the socket, like every other session operation.
- A gh-aw workflow's frontmatter `sandbox:` is gh-aw's own key; only an agent script's is read as a profile.
- In WSL, Windows programs start through the interop handler of `binfmt_misc`, which the sandbox cannot block; hiding what the handler needs keeps interop on for the user's own shells.
  Windows drives are read from `/proc/self/mounts`, since `[automount] root` or an `fstab` entry puts them outside `/mnt`.
  `WSL_INTEROP` is unset by `env -u` inside the sandbox: the engine's variables are only set on top, and an empty value is not unset.
  No write path may lie under a hidden drive: `srt` binds write paths back over its `denyRead` tmpfs.
  Hiding `/mnt` also hides `/mnt/wslg`, so GUI programs (X11, Wayland, Pulse) do not work in the sandbox.
