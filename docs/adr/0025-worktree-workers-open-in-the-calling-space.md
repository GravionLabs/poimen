# ADR 0025: Worktree workers open in the calling space

- Status: Superseded by [ADR 0041](0041-agents-started-without-asking-worktree-workers-other-spaces-and-cleanup.md)
- Date: 2026-12-01
- Issues: #1515, Feature #1516, Objective #1517, GravionLabs/skills#1304
- Builds on: [ADR 0012](0012-mcp-server-for-agent-sessions.md), [ADR 0018](0018-scoped-write-grant-and-lead-runs-for-orchestration.md)
- Superseded in part by: [ADR 0026](0026-worktree-starts-need-no-confirmation.md) (a worktree start needs no grant or confirmation once the user allowed it)

## Context

`start_agent` with `worktree` (#981) always made a new space on the new worktree. A `deliver-lead` run of one issue thus added a space for the lead and one per worker (implement, review) to the sidebar; after a few runs the sidebar was full of short-lived spaces. On 2026-12-01 the nixe sidebar showed `nixe-lead-issue-845-lead-…` and `nixe-feat-845-…` beside the `nixe` space for a single run. Workers that made their own worktree under `.claude/worktrees/` ran in the repository's space instead, so the placement depended on how the worktree was made, not on a rule.

## Decision

### Where a worker opens

- A `start_agent` with `worktree` opens the agent in the space it targets: `space`, or the caller's own space when `space` is absent. For a lead that is its own space, which is the repository's space when the lead runs there.
- The terminal gets the worktree as its directory. A new space is made only when the caller asks with `new_space: true`.

### How a space shows several workers

- Each worker gets a tab of its own, named after the terminal (`name`), so the caller names it after the issue and the role: `#845 implement`, `#845 review`.
- One worktree is one tab (#1549): a later worker of a worktree splits the tab of a terminal still running in that worktree in the same space; a worktree with no running terminal there gets a new tab.
- `tab.split` takes the optional `started_by`, so that a worker made by a split counts for the grant's limit and for `stop_terminal`; an old client without it still splits.

### Grant (ADR 0018)

- A worker in a granted space needs no new space, so nothing joins the grant; the worktree start itself still needs a grant with `worktrees` or the user's confirmation, as before.
- Reusing an existing worktree is covered only when everything open on it, spaces on it and terminals working in it, is in the caller's grant. A worktree the user opened in a space of their own still asks per call.
- `new_space: true` keeps the old behavior: the new space joins the grant when the start is covered.

### Cleanup

- The run that started the workers closes their terminals at the end (`stop_terminal` with `mode: close`; for `deliver-lead`: GravionLabs/skills#1304). Its tab closes with it; no space is left.
- poimen does not yet close the terminals of a worktree when the worktree is removed. That stays a follow-up of #1516 (done: [ADR 0027](0027-remove-the-worktrees-of-finished-workers.md)).

## Consequences

- A `deliver-lead` run of one issue opens no new space when its lead runs in the repository's space.
- `host-poimen` needs no change to get the new placement; it should name the worker terminals after the issue and role, and its cleanup closes them (skills#1304).
- A caller that relied on the new space (its id in the answer) gets the source space now and has to pass `new_space: true`.
