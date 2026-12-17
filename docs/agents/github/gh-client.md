# The `gh` client

Read before you touch the `gh` client, its cache or errors, or add a `gh` write.

## Decisions

- [ADR 0042](../../adr/0042-own-backend-one-poimen-binary-and-built-in-github-views-and-harnesses.md): GitHub views native in poimen over the `gh` CLI.

## Notes

- All GitHub access goes through the client in `poimen-core`, so tokens stay with `gh`.
  Never log tokens or headers.
- Only a GitHub `origin` remote makes a directory a GitHub repository: github.com or a `github.hosts` entry.
  The list is process-wide state (`github_hosts`), read from `config.json` on first use and set by the app's settings loader on every load;
  the server and the console do not reread it while they run.
- Reads are cached for 30 s, REST also with ETag revalidation on disk.
- A write must go through `Client::mutate` or `mutate_input`: they clear the repository's caches whatever the outcome, and an answer in flight before the write is not cached.
- Free text such as an issue body goes to `gh` on stdin, never as argv.
- Every client call takes the host of its repository: github.com runs plain `gh`, any other host runs with `GH_HOST` (`Runner::gh_on`).
  A runner that does not override `gh_on` drops the host, so a fake that must see it overrides it.
  Caches are per host.
  Not covered yet: bot triggers (`owner/name` without a host), `repos::ensure` and the doctor's `gh auth status`, which stay on github.com.
  The frontend `isGithubUrl` guard opens github.com and the configured `githubHosts` (`core/github-hosts.ts`).
