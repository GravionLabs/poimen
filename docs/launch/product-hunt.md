# Product Hunt: draft

> Draft for the owner (#2023).
> Not posted; the owner creates the product page under their own personal account and schedules it for the day `plan.md` names (#2025).
> Every claim matches the [guide](https://gravionlabs.github.io/poimen/guide/) or the [comparison page](https://gravionlabs.github.io/poimen/guide/compare).

## Rules that shape this text

From Product Hunt's help center, read on 15 December 2026 ([How to post a product](https://help.producthunt.com/en/articles/479557-how-to-post-a-product), [Build your product page](https://help.producthunt.com/en/articles/17834537-4-build-your-product-page)):

- Posted from a personal account, not a company account; a new account may need posting access first, so check it a week ahead.
- Name up to 40 characters, tagline up to 60 ("say exactly what the product does", no "the best" or "#1"), description up to 500.
- Logo 240×240 px; gallery at least one image, 1270×760 px recommended, three or more is stronger; video by link.
- Up to 3 launch tags; pricing Free.
- The maker comment (first comment) holds up to 5,000 characters and is pinned.
- Product link: a direct link where people download it, no shortener.
- A scheduled launch is reviewed and goes live at 00:01 Pacific time.
- Ask for feedback, never for upvotes.

## Name

`poimen`

## Tagline

Pick one (all under 60 characters):

1. `One window for all your AI coding agents` (40)
2. `Run coding agents side by side; terminals outlive the app` (57)
3. `Desktop app and TUI for Claude Code, Copilot CLI and more` (57)

## Link

<https://gravionlabs.github.io/poimen/>
Open source: <https://github.com/GravionLabs/poimen> (MIT).

## Launch tags

Developer Tools, Artificial Intelligence, Open Source.

## Pricing

Free.

## Description

Under 500 characters (471):

> Run Claude Code, Copilot CLI, Gemini CLI, opencode or any agent CLI side by side and see at a glance which one needs you. Terminals live in a server, not the app: close it, update it or let it crash, and your agents keep running. Reach agents on other machines over ssh with no open port, steer them from the desktop app or a TUI, let agents lead agents over MCP, and review their diffs like a pull request. New: a comparison page with other agent managers. Free and MIT.

Recount after any edit: `printf %s '<text>' | wc -m`.

## Gallery

1270×760 px each.
The screenshots are 1280×800 (`site/public/screenshots/`, dark variant); crop 5 px left and right and 20 px top and bottom, or let Product Hunt fit them.
The videos are rendered in the Pages build (#2012, #2013, #2014) and are not in the repository: take them from the published site after the release.

| # | File | Shows |
| --: | :-- | :-- |
| 1 | Video `app-tour.mp4` from the site (link it as the video) | The window: spaces, agents changing status, review |
| 2 | `window-dark.png` | Spaces in the sidebar, agents in tabs, their status |
| 3 | `blocked-dark.png` | A blocked agent marked on its card, the waiting count |
| 4 | `changes-comments-dark.png` | Review: a line comment on an agent's change |
| 5 | `machines-dark.png` | Remote machines over ssh |
| 6 | `flow-subagents-dark.png` | The Flow tab: subagents and skills of a run |
| 7 | Video `console.gif` from the site | The `poimen` TUI on the same server |
| 8 | `agent-board-dark.png` | Every agent sorted by what it needs |

Logo: `site/public/logo.png` is 128×128; Product Hunt recommends 240×240, so export a larger one from the logo source rather than scaling it up.

## Maker comment

Under 5,000 characters.

---

Hi Product Hunt 👋

I'm <NAME>, and I built poimen because I run many coding agents at once, some for hours, and kept losing them whenever the thing holding their terminals went away.

**What it does**

poimen is a desktop app and a TUI for running AI coding agents side by side.
The terminals live in `poimen-server`, which ships inside the installer, not in the app: close the window, update the app or let it crash, and your agents keep running.
Claude Code, GitHub Copilot CLI, Gemini CLI and opencode report working, blocked or done through their hooks, so the sidebar and the dock badge tell you who needs you; any other CLI runs as a harness.

**What makes it different**

- Remote machines over ssh with no open port: their spaces and agents sit next to yours.
- One server, two clients: the desktop app and the `poimen` TUI show the same terminals, also from a phone over ssh.
- Agents lead agents: an MCP server lets an agent start, prompt and wait for others, on their own worktrees if you like, and asks you before it touches another space.
- Usage limits: near a limit poimen asks before it starts an agent, and Claude agents can pause until the reset.
- Review like a pull request: diff, line comments back to the agent, commit and push, with GitHub and Azure DevOps views.

**New in this release**

A comparison page with Orca, Conductor, herdr, Emdash, Paradev, cmux, Claude Squad and T3 Code, every cell sourced, including where another tool fits better: <https://gravionlabs.github.io/poimen/guide/compare>.
Demo videos on the site, and an AUR package (`yay -S poimen-bin`).

**Who it's for**

Developers who run several agent CLIs at once on their own machines and want to see them in one place without giving up the terminal.

**Honest gaps**

No phone app yet (the TUI over ssh works), no cloud machines, and the macOS and Windows installers are not code-signed yet, so the system warns on the first start.

It's free and MIT: <https://gravionlabs.github.io/poimen/download>

**One question for you:** what makes you lose track of an agent today: too many windows, sessions that die, or not knowing which one waits for you?

---

## Sources of the claims

The same as in `show-hn.md`, "Sources of the claims".
