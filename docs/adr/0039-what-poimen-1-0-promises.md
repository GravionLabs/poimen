# ADR 0039: What poimen 1.0 promises

- Status: Accepted (owner decision 2026-12-17); release gate, experimental items, "Not part of 1.0" and feature freeze superseded in part by [ADR 0043](0043-poimen-1-0-scope-and-release-gate-from-own-use.md)
- Date: 2026-12-17
- Issues: #2073, Feature #2069
- Builds on: [ADR 0009](0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md) (server updates keep terminals), [ADR 0007](0007-plugin-system-with-sandboxed-worker-and-view-contexts.md) (built-in features and plugins)

## Context

poimen is released as 0.x, almost daily: 0.40 on 2026-11-28, 0.63 on 2026-12-16.
A minor version can change anything, and users have no way to tell which parts they can build on.
In the 30 days before 2026-12-17, 77 bugs were closed, and 95 in the 30 days before that.
The plan is a 1.0 release early in 2027, followed by the launch (M047).

There is no written definition of 1.0 yet.
"Ready for 1.0" cannot be checked, and nothing says what a 1.x release may not break.
Some promises already exist without that name: ADR 0009 keeps terminals across a server update and lets the app talk to a server one release behind, and CI checks this against the latest stable tag (`previous-release`).

## Decision

### What stays compatible across 1.x

From 1.0 on, a 1.x release does not break these interfaces.
A break needs a 2.0, or a documented deprecation that keeps the old form working for at least one minor release.

| Interface                                                | Promise                                                                                                                              |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Server protocol (`PROTOCOL_VERSION`, `docs/protocol.md`) | Additive only. An app and a server one minor release apart work together (ADR 0009); a server update keeps the terminals.            |
| User settings (`config.json`) and settings export        | A file written by any 1.x release is read by every later 1.x release. Keys are renamed only with a migration that reads the old key. |
| Project file (`docs/project-config.schema.json`)         | Additive only; an unknown field of a newer release is ignored, never an error.                                                       |
| `poimen` CLI                                             | Subcommands and flags of `poimen attach`, `poimen mcp` and the commands documented in `site/guide/console.md` keep their meaning.    |
| MCP tools of `poimen mcp`                                | Tool names and required parameters keep their meaning; new optional parameters and new tools are allowed.                            |
| Run records (`run.events`)                               | poimen keeps reading records of `"v": 1` as specified by GravionLabs/agent-events (see `site/guide/runs.md`).                        |
| Agent hooks                                              | Hooks installed by a 1.x release keep working after an update, or the update reinstalls them.                                        |

Not promised: the UI layout, the internal crates (`poimen-core`, `poimen-client` as a library), file formats under the app's state directory that no user writes, and anything marked experimental in the guide.

### What must be true to release 1.0

1. **Stability window**: 14 days on `release/next` in which no bug is opened against a feature older than the release it was found in (a regression).
   The window restarts at each such bug.
   A count of releases is not used, since releases are almost daily.
2. **Manual acceptance** of `docs/manual-acceptance.md` passed on macOS, Windows and Linux on a release from the stability window (#2072).
3. **No open bug labeled critical**, and no open bug that ends terminals or loses user data.
4. **Signed Windows build** (SignPath, #1598), or an explicit waiver by the owner recorded in the release PR, if the signing is not granted in time.
5. **The compatibility checks run in CI**: `previous-release` for the protocol and the host adoption, and a settings test that reads the settings fixture of the previous release.

### In 1.0 as experimental

These ship in 1.0, marked experimental in the guide: they carry none of the compatibility promises above, and a bug in them does not restart the stability window unless it ends terminals or loses user data.

- **Relay and paired devices** (ADR 0037): the server connects to a configured relay and serves paired devices (#1994), with the self-hosting guide (#2002). The paired-devices settings already ship; without #1994 they would show a setting that does nothing.
- **GitHub Agentic Workflows** (ADR 0038): besides the local run that already ships, the preview and approval of safe outputs (#1889), the cloud runs in the Runs view and on the board (#1891), and starting, trying and cancelling a workflow on GitHub (#1892). gh-aw support is what sets poimen apart from other agent tools, so it is in 1.0 even though its format may still change.

### Not part of 1.0

- The phone app (ADR 0037) is not a release condition: it ships when the App Store and Google Play accept it, on its own schedule.
- gh-aw triggers through the scheduler and the bots (#1890) and the `act` experiment (#1893) follow 1.0.
- Linear as a task source, checkpoints and worktree run scripts follow 1.0.
- The plugin system (ADR 0007) is not built for 1.0; the GravionLabs workflow features (Deliver) are a built-in feature that can be turned off (#2080).

### Feature freeze

From 2027-01-10 on, `release/next` takes fixes only. Before that it takes no new feature areas beyond the items of Feature #2069, the enterprise build (Feature #2070) and the experimental items above. The stability window starts no earlier than the freeze.

## Consequences

- Users and tool authors can build on the listed interfaces; changes to them need more care and a test that reads the old form.
- A protocol break, which today is allowed as a `PROTOCOL_VERSION` step that the app handles as `Incompatible`, is no longer allowed in 1.x.
- The release date follows the stability window, not a calendar; the window is the part loops cannot shorten.
- The settings fixture test is new work (part of Feature #2069).

## Alternatives

- **A fixed date for 1.0**: rejected; it would release whatever state the date meets, and the launch depends on a stable first impression.
- **"Two releases in a row without a regression"** (first draft of Feature #2069): rejected; with almost daily releases it is met in two days.
- **Semantic versioning of every interface separately** (protocol version, project file version): already partly true (`PROTOCOL_VERSION`), but users read one version number; the promises above bind it to that number.
- **Including the phone app in 1.0**: rejected by the owner (2026-12-17); it is not needed for the desktop and console use 1.0 stands for.
