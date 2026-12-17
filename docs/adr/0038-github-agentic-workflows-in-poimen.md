# ADR 0038: GitHub Agentic Workflows in poimen

- Status: Superseded by [ADR 0040](0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md)
- Date: 2026-12-12
- Issues: #1887, Feature #1886; the sibling PBIs are refined after this ADR is accepted
- Builds on: [ADR 0019](0019-agent-scripts-format-and-runner.md) (agent scripts and their trust), [ADR 0020](0020-triggered-runs-of-agent-scripts.md) (triggered runs and their consent), [ADR 0012](0012-mcp-server-for-agent-sessions.md) (permissions of writes), [ADR 0016](0016-poimen-hosts-the-sessions-of-scripted-runs.md) (scripted runs)

## Context

GitHub Agentic Workflows (gh-aw) define an agent in a Markdown file with frontmatter.
`gh aw compile` turns it into a `.lock.yml` GitHub Actions workflow, which runs the agent in a container with a network firewall, a threat-detection pass, and "safe outputs": the agent writes its intended GitHub writes (issues, comments, pull requests) and a separate job applies them.

poimen runs agent scripts ([ADR 0019](0019-agent-scripts-format-and-runner.md)) and triggered runs of them ([ADR 0020](0020-triggered-runs-of-agent-scripts.md)), but it knows nothing of gh-aw.
Users who have a gh-aw workflow cannot run it locally from poimen, cannot see its cloud runs next to local ones, and cannot tell what a local run would write.
No decision says how a gh-aw file maps to a local run, how safe outputs are simulated, or how cloud runs are shown.

## Decision

### Mapping a gh-aw file to an agent script run

A gh-aw file is read as an agent script of [ADR 0019](0019-agent-scripts-format-and-runner.md).
The mapping of the frontmatter:

| gh-aw frontmatter | Agent script run |
| --- | --- |
| `engine` (`engine.id`), `engine.model` | the harness and the model; `engine: copilot` runs the Copilot harness |
| `tools`: bash allowlist, `github` toolsets, `edit`, `web-fetch` | the print-mode tool permission (`tools` and the allowed-tool list of the harness, ADR 0019); each gh-aw tool maps to the harness tools that do the same, and a tool with no equivalent is refused |
| `timeout-minutes` | `timeout` |
| `max-turns` | a limit on the turns of the print-mode call, when the harness has one; otherwise the run is refused |
| `on.workflow_dispatch.inputs` | the inputs of the script (ADR 0019) |
| the prompt body | the prompt body of the script |

Refused, so the run does not start and names the key:

- custom `steps`, `jobs`, `container` and `services`: they run code that poimen does not supervise;
- `imports:` and `skills:` that are not pinned to a commit SHA, and remote imports of any kind that poimen cannot fetch with a pinned reference.

Ignored with a notice in the run (the run starts, the notice names the key and why it has no effect locally):

- `network`: the local run has no firewall (see below);
- `permissions`: the local run uses the user's own GitHub login (`gh`), not a token of the workflow;
- `runs-on`: the run is local.

### Where the reader lives

The reader of gh-aw files (parsing the frontmatter, the mapping above, the refusals and notices) lives in GravionLabs/agent-scripts, shared with nixe.
poimen uses it as a library, the same as the agent-script format of ADR 0019.
poimen does not keep a second parser.
(Owner decision, 2026-12-12.)

### Harness that is not set up

A workflow with `engine: copilot` runs with the Copilot harness the user has declared and set up.
When that harness is not set up, the run does not start and says why (owner decision, 2026-12-12).
poimen does not pick another engine instead.

### Safe outputs

A gh-aw agent does not write to GitHub.
It calls safe-output tools (`create-issue`, `add-comment`, `create-pull-request`, and the others gh-aw defines), and a later job applies them.
A local run simulates this:

- poimen serves a local MCP server to the agent that offers the gh-aw safe-output tool names with the same arguments;
- a call does not write anything; it adds an item to a preview list in the app;
- the user approves each item on its own; there is no approval of the whole run at once, so every write is seen before it happens;
- an approved item is applied with `gh` under the user's login;
- an item the user rejects, or a run the user closes, writes nothing.

A trusted workflow may not skip the preview.
Trust covers that the file is the one the user reviewed; it does not cover what the agent decides to write, and a local run has no threat detection to catch it (owner decision, 2026-12-12).
The same applies to a run started by a trigger of ADR 0020.

### Trust

A gh-aw file is trusted as a `trustedScripts` entry of [ADR 0019](0019-agent-scripts-format-and-runner.md), per file hash.
A change to the file changes the hash and the file needs trust again.
A workflow that has triggers (its `on:` events, or a schedule) needs the trust of this rule and the consent of [ADR 0020](0020-triggered-runs-of-agent-scripts.md) before a trigger starts it.

### `${{ github.* }}` expressions

An expression such as `${{ github.event.issue.number }}` gets a value from the event context of the issue or the pull request the user chose in the GitHub view.
When the user has chosen none, the run is refused and says so; poimen does not invent an event.
Other expressions (`${{ secrets.* }}`, `${{ env.* }}`, `${{ steps.* }}`) are refused, since a local run has no such context.

### Cloud runs

Cloud runs are read with `gh`: `gh run list` for the `.lock.yml` workflows of the space's repository, and `gh aw logs` and `gh aw audit` for the detail of one run.
They are polled while the app runs, only for repositories that have a space, so a failed run reaches the agent board and the notifications without the Runs view open.
The interval is a user setting (default 60 seconds).
A run that has finished is cached by its run id and is not read again, since it does not change.
Cloud runs are shown in the Runs view as read-only entries, marked as cloud.
They are not agent-events runs: a cloud run has no event stream of poimen's hooks, and poimen does not write its events into `run.events`.

### What a local run does not reproduce

A local run does not reproduce gh-aw's network firewall and threat detection.
The app says so on each local gh-aw run, and the preview of safe outputs is the only check on writes.

Options considered for running the cloud workflow itself:

- **native reader** (chosen): the mapping above in agent-scripts, a local run in poimen, cloud runs read with `gh`;
- **`act`**: runs the `.lock.yml` workflow in containers on the user's machine; not decided here: the spike #1893 finds out whether a compiled gh-aw workflow runs under `act` at all, and its finding decides whether a run with `act` is added beside the native reader;
- **trial repository only**: the user tests a workflow in a throwaway repository on GitHub; no local run, no preview, and it costs GitHub Actions minutes.

## Consequences

- The sibling PBIs (the mapping, the preview, the trust rule, the cloud-run reader) follow this ADR once it is accepted.
- agent-scripts gets a gh-aw reader that nixe can also use.
- A gh-aw run locally is less safe than in the cloud (no firewall, no threat detection); the preview of safe outputs and the refusals are what keep it bounded.
- Cloud runs cost `gh` calls; the interval setting and the cache keep them small.
- Whether poimen also runs the compiled workflow with `act` follows the spike #1893, not this ADR.

## Alternatives

- Local run in a container that copies gh-aw's firewall: rejected for now; it needs Docker and a network policy per platform, and it reproduces only part of the cloud run.
- Let a trusted workflow write without the preview: rejected (see Safe outputs).
- Store gh-aw files in poimen's own parser: rejected; the parser is shared with nixe.
