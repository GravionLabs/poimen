# The `gh` client

## Decisions

- [ADR 0042](../../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md)

## Notes

- All GitHub access goes through the client in `poimen-core`, so tokens stay with `gh`.
  Never log tokens or headers.
- Only a GitHub `origin` remote makes a directory a GitHub repository: github.com or a `github.hosts` entry.
  The list is process-wide state (`github_hosts`), read from `config.json` on first use and set by the app's settings loader on every load;
  the server and the console do not reread it while they run.
- A write must go through `Client::mutate` or `mutate_input`: they clear the repository's caches whatever the outcome, and an answer in flight before the write is not cached.
- Free text such as an issue body goes to `gh` on stdin, never as argv.
- Every client call takes the host of its repository: github.com runs plain `gh`, any other host runs with `GH_HOST` (`Runner::gh_on`).
  A runner that does not override `gh_on` drops the host, so a fake that must see it overrides it.
  Caches are per host.
  The frontend `isGithubUrl` guard opens github.com and the configured `githubHosts` (`core/github-hosts.ts`).
