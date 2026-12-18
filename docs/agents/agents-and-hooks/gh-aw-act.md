# gh-aw workflows under `act`

Read before you plan or try to run a compiled gh-aw workflow (`.lock.yml`) on the user's machine.

Verdict (2026-12-18, `act` 0.2.99, `gh aw` 1.4.8, Docker 29.10.2, Linux): **it fails, and flags alone do not fix it.**
Running the compiled workflow with `act` is not planned.
The workflow had `engine: claude`, `create-issue` and `safe-outputs: staged: true`.
No model was called: the API key was fake and the API proxy answered 401.

## Before you run `act` at all

- **`act` hands your `gh` login to the workflow.**
  Without `-s GITHUB_TOKEN=…` it passes the token of `gh auth token` as `github.token`, with every scope of that login, also with another `HOME`.
  A dummy value replaces it.
  Cloning actions then fails, so clone them first and add `--action-offline-mode`.
- **The agent container uses the Docker host, not the `act` job container.**
  gh-aw's firewall starts it as a sibling container and runs the agent with a `chroot` into the host's filesystem.
  An agent run appears to write `/root/.claude/settings.json` on the host: the file it created was there again in the next run.
  This was not read on the host.

## What stops it, in order

The unchanged file fails `act`'s schema check (`concurrency.queue`, `cache-mode`), which no flag turns off.
These edits to the lock file were needed, so `gh aw compile` undoes them every time:

| Edit                                                                    | Why                                                                             |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| delete `concurrency.queue` and `cache-mode`                             | unknown to `act`                                                                |
| `${{ runner.temp }}` to a fixed path                                    | `act` gives `/tmp`, which gh-aw refuses; `--env RUNNER_TEMP` does not change it |
| `upload-artifact` v7 and `download-artifact` v8 to v4                   | `act`'s artifact server rejects v7 (`unknown field "mime_type"`)                |
| `${{ job.workflow_ref }}`, `job.workflow_sha`, `job.check_run_id` fixed | unknown to `act`; the run info and the safe-output handler need them            |

With the edits, these flags got every job to start:

```sh
act workflow_dispatch -b -s GITHUB_TOKEN=<dummy> --action-offline-mode \
  -P ubuntu-latest=catthehacker/ubuntu:act-latest -P ubuntu-slim=catthehacker/ubuntu:act-latest \
  --artifact-server-path <dir> \
  --env RUNNER_TEMP=<dir below /tmp> --env RUNNER_TOOL_CACHE=<dir below /tmp> \
  --env GITHUB_REPOSITORY_ID=1 --env GITHUB_REPOSITORY_OWNER_ID=1 \
  --container-options "-v /tmp:/tmp"
```

- `ubuntu-slim` needs its own `-P`.
- `/tmp` is shared because the MCP gateway and the agent are sibling containers that read `/tmp/gh-aw` from the host.
  `/tmp/gh-aw` stays behind, partly owned by root.
- Without `RUNNER_TOOL_CACHE` in a shared directory the agent exits 127: the host has no Node where the job installed it.

## How far it got

- Activation, the MCP gateway, the firewall containers and Claude Code started; the model call got 401.
- Threat detection fails without a model, and `safe_outputs` waits for it.
- Staged mode holds: with the agent and detection steps replaced by stubs, a hand-written `create_issue` item and no wait for detection, `safe_outputs` printed `Staged Mode Preview — Would create issue` and wrote nothing.
  A `body` under 20 characters is dropped at ingestion with only a warning.
