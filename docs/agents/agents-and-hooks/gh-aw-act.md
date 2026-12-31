# gh-aw workflows under `act`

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
