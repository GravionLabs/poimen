# Agent sandbox

Read before you touch the sandbox profiles, the `srt` settings or what starts under them (`poimen-server/src/sandbox.rs`).

- `srt` starts bubblewrap with `--new-session`, so sandboxed processes have no controlling terminal: no SIGWINCH from the kernel (the pty host sends it), no `/dev/tty`, and Ctrl-C in cooked mode ends the whole sandbox.
- `srt` leaves a write path that does not exist out of the sandbox, so the server creates the directories the agent owns first.
- `srt` sets `TMPDIR` to `/tmp/claude` inside.
- On Linux the sandbox has its own network namespace, so an sccache server of the host is out of reach; `RUSTC_WRAPPER` is emptied.
- A sandboxed process can rewrite the `.git` file of its worktree; the common git directory is writable only when it points back to the worktree.
- A sandboxed process cannot delete a file outside its write paths: the server removes the event file of a triggered run.
- The poimen socket is reachable from inside, so the permissions of the session operations are what keeps a sandboxed agent from starting an unsandboxed one.
- An agent start is typed into a shell, so the wrapping is a `sandbox-run` line in front of it (`poimen_core::sandbox_profile`), not a server method:
  it works for a typed command, a space's start command and a program terminal alike, and a shell or server that cannot run it starts nothing.
  The client resolves the profile (its own settings, also for a remote machine).
- A sandboxed terminal is neither hibernated nor revived: the resume types the bare harness command.
  A sandboxed process can report the end of its own sandbox over the socket, like every other session operation.
- A gh-aw workflow's frontmatter `sandbox:` is gh-aw's own key; only an agent script's is read as a profile.
