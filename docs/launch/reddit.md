# Reddit: drafts

> Draft for the owner (#2023).
> Not posted; the owner posts each text under their own account on the days `plan.md` names (#2025).
> Every claim matches the [guide](https://gravionlabs.github.io/poimen/guide/) or the [comparison page](https://gravionlabs.github.io/poimen/guide/compare).

## Subreddit rules

Reddit refuses automated reads, so the rules below could not be read for this draft (15 December 2026).
**Read each subreddit's rules in a browser before posting, fill in the table, and change the text where a rule asks for it.**

| Subreddit | Rules | Sidebar and wiki | Checked on | Self-promotion allowed as a post? | Required flair | Other limits (karma, ratio, weekly thread) |
| :-- | :-- | :-- | :-- | :-- | :-- | :-- |
| r/ClaudeAI | <https://www.reddit.com/r/ClaudeAI/about/rules> | <https://www.reddit.com/r/ClaudeAI/about> | | | | |
| r/ChatGPTCoding | <https://www.reddit.com/r/ChatGPTCoding/about/rules> | <https://www.reddit.com/r/ChatGPTCoding/about> | | | | |

Hints from secondary sources, not verified against the rules:

- r/ClaudeAI has had a **"Built with Claude"** post flair for showing projects; Anthropic's 2025 contest asked such posts to say what was built, how, show a screenshot or demo, and the prompts used ([contest rules](https://support.claude.com/en/articles/12003471-built-with-claude-contest-official-rules), expired).
  The r/ClaudeAI draft below follows that shape.
- r/ChatGPTCoding has run recurring **self-promotion threads** for personal projects, and a bot removed posts from accounts with too little karma (seen on Reddit mirrors, 2024).
  If its rules still send projects to that thread, post the short version there instead of a post of its own.

Reddit-wide: the [Reddit Content Policy](https://redditinc.com/policies/content-policy) applies too; Reddit's help center has a page on self-promotion, check it next to the subreddit rules.

Both drafts say plainly that the owner made poimen, link the site, ask a question back, and ask for no upvotes.

## r/ClaudeAI

Flair: "Built with Claude" if the rules still have it, else what they name for projects.

**Title** (under 300 characters, Reddit's limit):

`I built an open-source desktop app to run many Claude Code sessions side by side; the terminals survive app updates and crashes`

**Body:**

---

I run a lot of Claude Code sessions at once, often for hours, and I kept losing them whenever whatever held the terminal went away.
So I built **poimen** (my own project, MIT, free): <https://gravionlabs.github.io/poimen/>

**What it is.** A desktop app and a TUI, both clients of one per-user server, `poimen-server`, that owns the terminals.
Close the app, update it or let it crash: your Claude sessions keep running and you reattach.

**What it does for Claude Code:**

- Status from Claude Code's own hooks: working, blocked (with the tool it asks for), done. A blocked session rings on its tab and sidebar row; one shortcut jumps to the next one waiting.
- Usage limits in the status bar. Near a limit poimen asks before it starts another agent, and (opt-in) a Claude agent pauses before its next tool call and goes on after the reset instead of failing.
- Hibernation (opt-in): a session that has been done for a while is ended and resumed when you open it again; the terminal stays.
- An MCP server, so a Claude session can start, prompt and wait for other sessions, each on its own git worktree, and poimen asks you before it touches another space.
- The Flow tab draws a run as a graph of subagents and skills; the Changes tab shows the diff with line comments that go back to Claude as one prompt.

It also runs Copilot CLI, Gemini CLI, opencode or any other CLI, and reaches other machines over ssh with no open port.

**How it was built.** <OWNER: one or two sentences on how Claude Code helped build poimen, for example the agent workflow and a prompt you used, if the flair asks for it.>

**New:** a page that compares poimen with Orca, Conductor, herdr, Emdash, Paradev, cmux, Claude Squad and T3 Code, every cell sourced, including where another tool fits better: <https://gravionlabs.github.io/poimen/guide/compare>

Gaps: no phone app yet (the TUI over ssh works from a phone), and the macOS and Windows installers are not code-signed yet.

Download (macOS Apple Silicon, Windows, Linux, AUR): <https://gravionlabs.github.io/poimen/download>

How do you keep track of many Claude sessions today?

---

Pictures: `blocked-dark.png` and `flow-subagents-dark.png` from `site/public/screenshots/`, or the app tour video from the site, if the subreddit allows media in a text post.

## r/ChatGPTCoding

Flair: what the rules name for projects or resources.

**Title:**

`Open-source desktop app + TUI to run Claude Code, Copilot CLI, Gemini CLI and opencode side by side (terminals outlive the app)`

**Body:**

---

I made **poimen** (my own project, MIT, free) to run several coding agents at once without losing them: <https://gravionlabs.github.io/poimen/>

- **Any agent CLI.** Claude Code, GitHub Copilot CLI, Gemini CLI and opencode report working, blocked or done through their hooks; any other CLI runs as a harness.
- **Terminals outlive the app.** A per-user server owns them; closing, updating or a crash of the app ends nothing.
- **Desktop app and TUI on one server.** The same terminals in both, also from a phone over ssh.
- **Remote machines** over ssh with no open port.
- **Worktree per task** from a GitHub issue, and review like a pull request: diff, line comments back to the agent, commit and push.
- **Agents that lead agents** over MCP, with confirmation before they touch another space.

**New:** a comparison with Orca, Conductor, herdr, Emdash, Paradev, cmux, Claude Squad and T3 Code, sourced cell by cell, including where another tool fits better: <https://gravionlabs.github.io/poimen/guide/compare>

Gaps: no phone app, no cloud machines (your own machines only), installers not code-signed yet.

Which agent CLIs do you run together, and what breaks first when you run several?

---

Short version, for a self-promotion thread:

> **poimen**: open-source (MIT) desktop app and TUI to run Claude Code, Copilot CLI, Gemini CLI, opencode or any agent CLI side by side. A server owns the terminals, so closing or updating the app ends nothing; remote machines over ssh; review agent diffs like a PR. Comparison with other agent managers: <https://gravionlabs.github.io/poimen/guide/compare>. Site: <https://gravionlabs.github.io/poimen/>

## Sources of the claims

The same as in `show-hn.md`, "Sources of the claims", plus [Agents, Attention](https://gravionlabs.github.io/poimen/guide/agents#attention) (jump to the next waiting agent), [Accounts and limits, Hibernate idle agents](https://gravionlabs.github.io/poimen/guide/accounts-and-limits#hibernate-idle-agents), [Accounts and limits, Pause at a limit](https://gravionlabs.github.io/poimen/guide/accounts-and-limits#pause-at-a-limit), [Agents, Subagents and the Flow tab](https://gravionlabs.github.io/poimen/guide/agents#subagents-and-the-flow-tab) and [GitHub and tasks](https://gravionlabs.github.io/poimen/guide/github).
