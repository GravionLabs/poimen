# Show HN: draft

> Draft for the owner (#2023).
> Not posted; the owner edits it and posts it under their own name on the day `plan.md` names (#2025).
> Every claim matches the [guide](https://gravionlabs.github.io/poimen/guide/) or the [comparison page](https://gravionlabs.github.io/poimen/guide/compare); check the links once more before posting.

## Rules that shape this text

From the [Show HN guidelines](https://news.ycombinator.com/showhn.html), read on 15 December 2026:

- Show HN is for something people can run; blog posts are off topic as a Show HN.
  So the submission links the **site**, and the blog post goes into the first comment.
- The title starts with "Show HN".
- Make it easy to try, without a signup: the download page needs none.
- No asking friends to upvote or comment.
- New features of an existing project rarely qualify; this is the first Show HN of poimen.

## Title

Under 80 characters (Hacker News cuts titles at 80).
Pick one:

1. `Show HN: Poimen – one window for AI coding agents, terminals survive restarts` (77)
2. `Show HN: Poimen – run many coding agents; their terminals outlive the app` (73)
3. `Show HN: Poimen – an open-source manager for Claude Code and other agent CLIs` (77)

Recount after any edit: `printf %s '<title>' | wc -m`.

## URL

<https://gravionlabs.github.io/poimen/>

## First comment

Post it right after the submission.

---

Hi HN, I built poimen because I run many coding agents at once, some for hours, and kept losing them to whatever held their terminals.

poimen is a desktop app (Tauri, Angular) and a TUI/CLI, both clients of one per-user server, `poimen-server`, that owns the terminals.
Closing the window, updating the app or a crash of the app only closes a view; the agents keep running and you reattach.
The writeup on how a server update keeps terminals alive too (a small `poimen-pty-host` process per terminal that the new server adopts) is here: <BLOG-URL>

What is new in this release:

- A [comparison page](https://gravionlabs.github.io/poimen/guide/compare) with Orca, Conductor, herdr, Emdash, Paradev, cmux, Claude Squad and T3 Code, every cell with a source and a check date, including where another tool fits better.
- Short demo videos of the app and the console on the [site](https://gravionlabs.github.io/poimen/).
- An AUR package: `yay -S poimen-bin`.

What it does today:

- **Agent status from hooks**: Claude Code, GitHub Copilot CLI, Gemini CLI and opencode report working, blocked or done; any other CLI runs as a harness. Blocked agents ring on their tab and sidebar row.
- **Remote machines over ssh**, with no open port: spaces and agents of another computer next to yours.
- **The same terminals in the app and in the TUI**, also from a phone over any ssh client.
- **An MCP server** so an agent can start, prompt and wait for other agents, each on its own worktree if you like; starts in other spaces ask you first.
- **Usage limits**: near a limit poimen asks before it starts an agent, and Claude agents can pause until the reset instead of failing.
- **Review like a PR**: the diff of an agent's work, line comments sent back as one prompt, commit and push; GitHub and Azure DevOps views.

Gaps, so you don't have to find them: no phone app yet (the TUI over ssh is the way), no cloud machines (your own machines only), and the macOS and Windows installers are not code-signed yet, so the system warns on the first start.

It's MIT and free; installers for macOS (Apple Silicon), Windows x64 and Linux: <https://gravionlabs.github.io/poimen/download>
Source: <https://github.com/GravionLabs/poimen>

I'm happy to answer questions about the PTY host, the protocol, or how agents lead other agents over MCP.

---

## Sources of the claims

| Claim | Source |
| :-- | :-- |
| App and TUI on one server; closing or a crash ends nothing | [Console](https://gravionlabs.github.io/poimen/guide/console), [Terminals](https://gravionlabs.github.io/poimen/guide/terminals#closing-never-ends-a-terminal), [Installation](https://gravionlabs.github.io/poimen/guide/installation#prerequisites) |
| Updating keeps terminals running | [FAQ, How do I update?](https://gravionlabs.github.io/poimen/guide/faq#how-do-i-update), blog post |
| Hooks of four CLIs, any CLI as a harness | [Agents](https://gravionlabs.github.io/poimen/guide/agents#status-from-hooks), [Compare](https://gravionlabs.github.io/poimen/guide/compare#features) |
| Remote machines over ssh, no open port | [Remote machines](https://gravionlabs.github.io/poimen/guide/remote-machines) |
| TUI from a phone | [Console, Attach from a phone](https://gravionlabs.github.io/poimen/guide/console#attach-from-a-phone) |
| MCP: start, prompt, wait; confirmation for other spaces | [MCP server](https://gravionlabs.github.io/poimen/guide/mcp#confirmation) |
| Start gate and pause at a limit | [Accounts and limits](https://gravionlabs.github.io/poimen/guide/accounts-and-limits#the-start-gate) |
| Diff, line comments, commit and push; GitHub and Azure DevOps | [Changes](https://gravionlabs.github.io/poimen/guide/changes), [GitHub](https://gravionlabs.github.io/poimen/guide/github), README |
| No phone app, no cloud VMs, unsigned installers | [Compare, When another tool fits better](https://gravionlabs.github.io/poimen/guide/compare#when-another-tool-fits-better) |
| Platforms, MIT, free | [Compare, Platforms](https://gravionlabs.github.io/poimen/guide/compare#platforms-license-and-price) |
