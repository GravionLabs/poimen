# ADR 0036: Bots with a home, polled GitHub triggers and limits

- Status: Superseded by [ADR 0040](0040-scripted-runs-agent-scripts-triggered-runs-and-gh-aw.md)
- Date: 2026-12-07
- Issues: #1840, Feature #962; decides for #1841, #1842 and #1843
- Builds on: [ADR 0019](0019-agent-scripts-format-and-runner.md) (agent scripts and their trust), [ADR 0033](0033-limit-aware-pause-per-harness-account.md) (start gate)
- Amends: [ADR 0020](0020-triggered-runs-of-agent-scripts.md), section "Event triggers"

## Context

ADR 0020 lets a schedule start an agent script and leaves event triggers to Feature #962.
A script with a schedule can already act as a standing agent, but nothing says what a bot is, which GitHub events may start one, or which limits hold.

An event trigger starts a run because of something another person did, when they did it.
This needs a rule for who can cause an event and a bound on how often it can start a run.

## Decision

### What a bot is

A bot is a git repository of its own, the **bot home**, with:

- `SOUL.md`: the identity of the bot, written by the user.
- `MEMORY.md`: what the bot keeps between runs; the bot updates it.
- `inbox/`: the events that started or would have started a run; ignored by git.
- One project agent script in `.agents/scripts/` (ADR 0019), whose prompt reads `SOUL.md`, `MEMORY.md` and `inbox/` first.

A bot is **no new kind of space, run or wire object**.
Its home is opened as a normal space, its script is trusted and consented to as every scheduled script (ADR 0019 "Storage and trust", ADR 0020 "Limits and consent"), and its runs are triggered runs in the Runs view.
It reports there and in the notification center.
Bots are local: there are no bots on remote machines.

### Triggers

1. **Cron:** the schedule of ADR 0020, unchanged.
2. **`ci_failed`:** a workflow run of a GitHub repository completed with `failure` on a branch of that repository: `{ github: "owner/repo", event: "ci_failed" }`.
3. **`issue_labeled`:** a named label was added to an issue: `{ github: "owner/repo", event: "issue_labeled", label: "<name>" }`.

The two GitHub triggers are for bots only (a script in a repository with `SOUL.md`).
The consent dialog names them before the user consents.
The local `poimen-server` learns of the events by **polling GitHub with `gh`**, with the login of the user and no token handled by poimen.
Without a consented GitHub trigger `gh` is never called.
The first poll of a trigger only records the newest event, so nothing from before the consent starts a run.

Not triggers:

- **Webhook:** GitHub can only reach an open port on the user's machine or a hosted relay, and poimen has neither.
- **File watch:** the bot itself writes files in its home, so a watch invites a run that starts the next one, and no use is known that a schedule does not cover.
- **Comment events** (issue comments, review comments): anyone who can comment could start an agent as often as they like and choose when, with their own text as its occasion.

### Who can cause an event

- **A label** needs triage rights on the repository.
  A label that an issue form, an issue template or a workflow applies automatically is the exception: then whoever opens an issue can cause the event.
  The user picks a label that nothing applies on its own.
- **A failed run** counts only when its head repository is the repository itself, **never a fork**.
  A workflow that outsiders can start on a branch of the repository (for example on `issues` or `issue_comment`) still counts, so an outsider can cause its failure.

**Titles stay untrusted text.**
An event file in `inbox/` holds identifiers, the title, the branch or label and the URL: no bodies, comments or logs.
The title of an issue or of a run is written by somebody else, also when a trusted person added the label, and it may carry instructions (prompt injection).

### Limits

- **Unchanged from ADR 0020:** the tools of a triggered run (`Read`, `Grep`, `Glob`, `Edit`, `Write` inside the bot home), the denied paths, the runs per day (24 by default, counted over all triggers of the script), and the global pause.
  The other rules of a triggered run hold too: the switch of the script, the trusted hash and no overlap.
- **A poll every 5 minutes.**
  A missing `gh`, no login, no network or a rate limit starts nothing and lengthens the wait.
- **The events of one poll give one run** of the bot.
  An event that arrives while the pause, the switch, the limit, a running run, the trust or the start gate blocks is written to `inbox/`, recorded as skipped and not started later on its own.
- **Cost:** the `timeout` of the script (ADR 0019) and the start gate of ADR 0033 bound it.
  A bot has **no token limit of its own**.
- **No GitHub writes.**
  poimen only reads from GitHub for a bot, and the run has no shell and no network tool, so it cannot comment, label or push.

### Memory

**Injected text can end up in `MEMORY.md`, and so in every later run** that reads it.
The same holds for `SOUL.md`, which the denied paths of ADR 0020 do not cover.
The limits of a run do not remove such text.
**The user reviews the bot home with git:** `git diff` shows what the runs changed, a commit accepts it and a restore discards it.
A run cannot commit (`.git` is a denied path).
`inbox/` is ignored and so not part of that review.

## Consequences

- Another person can now cause an agent to start on the user's machine and account, within the limits above.
- A bot cannot answer on GitHub; it writes into its home and the user acts on it.
- An event is up to 5 minutes late, and nothing is polled while `poimen-server` does not run.
- A busy repository can use up the runs per day, which then also skips the scheduled runs of the bot.
- A skipped event waits in `inbox/` until a later run reads it.
- `MEMORY.md` needs the user's attention: nobody else checks what a bot believes.
- Follow-ups: #1841 (create a bot), #1842 (trigger shape, consent and lists), #1843 (polling and starting).

## Alternatives

- **A bot as a new kind of space or object.** A second trust, scheduling and run model beside the one of agent scripts. Rejected.
- **A memory directory outside git.** Nothing would show what a run changed. Rejected.
- **A hosted event connector.** Events without delay, but a service to run and to trust. Out of scope of Feature #962.
- **A token limit per bot.** A second measure beside the start gate, which already watches the account. Not added.
- **GitHub comments as the report.** Needs consent for writes; a later decision.
