# ADR 0043: poimen 1.0 scope and release gate from own use

- Status: Accepted (owner decision 2026-12-18)
- Date: 2026-12-17
- Amended: 2026-12-22 (#2425, answers on the agent board), 2026-12-23 (#2426, items handed over by partition), 2026-12-25 (#2548, #2549, #2550, #2554, #2555, #2561, #2562, Features from the competitor comparison)
- Issues: #2069
- Supersedes: [ADR 0039](0039-what-poimen-1-0-promises.md) in part: the release gate, the experimental items, what is not part of 1.0 and the scope of the feature freeze
- Builds on: [ADR 0037](0037-phone-app-and-relay.md), [ADR 0038](0038-github-agentic-workflows-in-poimen.md)

## Context

ADR 0039 defines what 1.x keeps compatible and when 1.0 may be released.
Two of its parts no longer fit the owner's plan of 2026-12-17:

- **Scope.** The owner wants to use poimen at work as early as possible, which needs the enterprise build (Feature #2070).
  gh-aw is to be finished, including the triggers (#1890) and the `act` spike (#1893), and the phone app is to be mostly finished as an experimental feature.
  ADR 0039 left all three of these after 1.0.
- **Gate.** poimen has been built with poimen since its first release: the owner runs every agent session of this repository in it, all day.
  That daily use finds regressions sooner than a calendar window on its own does, but ADR 0039 does not name it, and has no way to tell a regression from a bug in new work.
  There is no `regression` or `critical` label either, so "no open bug labeled critical" could not be checked.

The compatibility promises of ADR 0039 ("What stays compatible across 1.x") stay as they are.

## Decision

### What must be true to release 1.0

This replaces "What must be true to release 1.0" of ADR 0039.

1. **Labels.** Triage labels a bug `regression` when it breaks something that an earlier release shipped, and `critical` when it blocks daily work or loses data.
   Only these labels count for the gate; a bug in new or experimental work does not, unless it ends terminals or loses user data.
2. **Stability window: 7 days of own daily use** of `release/next` builds with no new bug labeled both `regression` and `critical`.
   Each such bug restarts the window.
   A `regression` without `critical` is fixed, but it does not restart the window.
   The window starts no earlier than the feature freeze.
3. **Hard zero.** No open bug that ends a terminal, loses an agent session or loses output (the non-destructive rule, ADR 0009), whatever the window says.
4. **No crashes.** No panic of `poimen-server` or `poimen-pty-host` in the logs during the window.
5. **Upgrades.** The settings and project files of each of the last three stable releases are read by the candidate (fixture tests, as #2109 does for `config.json`), and `previous-release` in CI passes (host adoption and protocol, ADR 0009).
6. **Other platforms.** Own use covers Linux.
   macOS and Windows count through the manual acceptance of `docs/manual-acceptance.md` (#2072) on a build from the window, with no open gap labeled `critical`.
7. **CI.** `release/next` is green, and no e2e test failed and then passed on a retry in its last 20 runs.
8. **Signed Windows build.** The SignPath application (#1598) is filed; a signed build, or a waiver by the owner recorded in the release PR if the signing is not granted in time.

### In 1.0

- **Enterprise build** (Feature #2070): poimen builds for an organization on GitHub Enterprise Server without github.com.
  It comes first among the features, since it lets the owner use poimen at work.
- **GitHub Agentic Workflows** (Feature #1886, ADR 0038), experimental: everything of ADR 0039, plus the triggers through the scheduler and the bot polling (#1890) and the `act` spike (#1893).
- **Phone app and relay** (Feature #965, ADR 0037), experimental: the server serves paired devices (#1994), the app shell, its spaces and agents, answering and prompting, local notifications (#1997 to #2000), the relay guide (#2002) and the device tests (#2001).
  Publishing in the App Store and on Google Play (#2003) is not a release condition.

Experimental features carry none of the compatibility promises of ADR 0039.

### Feature freeze

This replaces "Not part of 1.0" and "Feature freeze" of ADR 0039.
Until the freeze, `release/next` takes only the items of Feature #2069 and the three features above.
Three exceptions, built before the freeze:

- Answering an agent's question on its card of the agent board (#2425, owner decision 2026-12-22).
- Opening an item that partition hands over, from a link or the command line (Feature #2426, owner decision 2026-12-23).
- These Features of the competitor comparison of 2026-12-25 (owner decision of the same day):
  - Codex CLI sessions (#2548).
  - Review threads in the Changes tab (#2549).
  - Watching a pull request (#2550).
  - Azure DevOps task start and agent actions (#2554).
  - System notifications, configurable (#2555); this replaces the decision of 2026-11-12 in #676.
  - A verify command (#2561).
  - A review guide (#2562).

What is not merged by the freeze follows 1.0; it does not move the date.

Linear as a task source (#1984), checkpoints (#1983), worktree run scripts (#1982), the deliver prompt (#2107) and the faster Windows hooks (#1713) follow 1.0.
From 2027-01-10 on, `release/next` takes fixes only; if one of the three features is not done by then, the owner moves the date or moves the rest of that feature after 1.0.
The plugin system (ADR 0007) is still not built for 1.0.

## Consequences

- The gate rests on the owner's daily use, which is real use and costs no extra work; it is also one person on one OS, which is why macOS and Windows rest on the manual acceptance.
- Triage gains two labels to set, and every bug needs the `regression` question answered.
- 1.0 gets three more features than ADR 0039 planned, so the freeze date is at risk; the window starts only after it.
- The exception of 2026-12-25 merges more new work shortly before the stability window starts, so a regression from it is more likely to show up in the window and restart it.
- The crash count and the e2e retry count need a way to read them (a script over the logs and the CI runs).
- Fixture tests for the project file are new work.

## Alternatives

- **The 14-day window of ADR 0039**: replaced; with daily own use, 7 days without a critical regression is enough signal, and a longer window mostly delays the release.
- **Every regression restarts the window**: rejected; cosmetic regressions would keep the window from ever closing while daily use goes on without trouble.
- **Enterprise build, gh-aw triggers and the phone app after 1.0** (ADR 0039): rejected by the owner (2026-12-17); the enterprise build is needed for use at work, gh-aw is what sets poimen apart, and the phone app ships as experimental.
- **Store publishing of the phone app as a release condition**: rejected; review times of the stores are outside our control.
