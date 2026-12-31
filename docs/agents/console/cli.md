# CLI commands

- The console holds no protocol code, only `poimen-client` requests.
- `wait` has an exit code per outcome and takes those of `session run` where they mean the same.
- `wait` runs the wait of `wait_agent` once per terminal, not `wait_any`, which caps the timeout and adds the report to its answer.
- `read --agent` leaves a report unread, unlike `read_agent`: a look from a shell is not the lead reading it.
- The `poimen integration` logic stays in the `poimen-server` lib instead of moving to `poimen-core`, because the hook mappers share `claude.rs` with the hook runner.
  The installed hooks keep calling `poimen-server hook`, so the console has to find that binary.
- `doctor` counts `server.json.bak` only when `server.json` is missing or older, because every save leaves a backup.
- The WSL interop test of `doctor` runs `cmd.exe` outside the sandbox first, because a sandbox run that fails says nothing when interop is off anyway.

## Remote machines

- The SSH connector and the machine config live in `poimen-client` and `poimen-core`, so the ssh options, `serverPath` and connection sharing are the app's.
  Each request is one ssh process; the mux reuses the connection.
- With `--machine` no local server is started and `POIMEN_TERMINAL_ID` is ignored, because it names a terminal of the local server.
- `mcp` stays local and refuses `--machine`.
- poimen only prints the command that repairs a machine, it never runs it.

## Limits

- `poimen limits` and the MCP tool `limit_state` give one answer, and `gated` uses the start gate's own rule, so it cannot disagree with a refused start.
- The server reads an account only while it is in use (a running agent of it or a subscribed client), so a script on an idle machine gets `"unknown"`.
- `poimen limits` exits 0 when gated, and it refuses `--machine` because the thresholds are those of the local config.

## `poimen session run`

- `idle` is not printed, and `blocked` does not end the wait.
- A session gets no `report_done` preamble: the script reads the result itself.

## Decisions

- [ADR 0042](../../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md)
- [ADR 0008](../../adr/0008-remote-machines-over-ssh.md)
- [ADR 0033](../../adr/0033-limit-aware-pause-per-harness-account.md)
- [ADR 0040](../../adr/0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md) "The session operation".
