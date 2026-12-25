# ADR 0022: First-run setup without network calls

- Status: Accepted
- Date: 2026-11-29
- Issues: #1442, Feature #1441
- Amended: 2026-11-30 (#1497): the `agent` step offers opencode, and a `notifications` step is added
- Amended: 2026-12-06 (#1382): opencode has hooks (a plugin), so the `integrations` step lists it
- Amended: 2026-12-25 (#2589): the `notifications` step also switches the system notifications
- Builds on: [ADR 0003](0003-own-terminal-backend-without-herdr.md), [ADR 0005](0005-github-views-and-agent-harnesses.md), [ADR 0012](0012-mcp-server-for-agent-sessions.md)

## Context

poimen has no ADR on onboarding. The comparison with stablyai/orca of 2026-11-19 listed feature tours as not adopted. Orca (compared at commit `dd9380bc057` on 2026-11-27) has a first-run setup flow with persisted state. A setup flow configures the app and is not a feature tour, but the owner has not yet confirmed that poimen wants one: **accepting this ADR is that confirmation**; rejecting it leaves the first start as it is.

Two things already happen on a first start, without a flow around them:

- `seed_space_defaults` (`core/seed-defaults.ts`, called once from `app.ts`) writes `spaces.layout` and `spaceTemplates` into `config.json` when it has neither key, with an agent pane per installed `claude`/`copilot`, a shell pane and the first installed agent as the default template's agent. The UI state flag `defaultsSeeded` remembers that it ran.
- `core/hooks-offer.ts` (`HooksOffer`, `hooks-dialog`) offers, once the server runs, to install the agent hooks and the `poimen mcp` entry. "Not now" is the UI state flag `hooksOfferDismissed`; `hooksSeen` brings the offer back when installed hooks go missing.

A new user does not learn which tools are missing (`git`, `gh`, a login, an agent CLI) until something fails. The checks exist as `machine.check` (`poimen-server/src/check.rs`), which the app asks of remote machines only.

## Decision

poimen has a first-run setup: one dialog (`app-dialog-shell`) with six steps for the local computer.

### Rule: no telemetry, no network call

- Setup sends no telemetry and records no usage. Nothing about its steps, choices or outcome leaves the computer.
- poimen opens no network connection in setup: no request of its own, no sign-in, clone, download, update check, server install or remote machine, and no web page opened by poimen. A missing tool or login is shown with the command the user runs.
- The `gh auth status` check runs the local `gh` CLI only; poimen makes no GitHub request and reads, shows and stores no token (never `--show-token`). `gh` itself tests a stored login against its configured host, so on a logged-in computer that process does reach the network. This is the one such case, and it is `gh`'s traffic with the user's login (ADR 0005). Offline, the step reports what `gh` answers and does not block.
- For that call the check sets `GH_TELEMETRY=false` and `GH_NO_UPDATE_NOTIFIER=1`, next to the `GH_PROMPT_DISABLED=1` it sets today.
- No step starts an agent session. Of an agent CLI it runs only the version query the hooks check already uses.

### Steps and what each writes

| Step (id)       | What the user does                                                                                    | Writes                                                                                                                                                         |
| --------------- | ----------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tools`         | Sees `git`, `gh`, the `gh` login, `claude` and `copilot` with the command to fix a gap; "Check again" | Nothing                                                                                                                                                        |
| `agent`         | Picks the default agent among the installed ones of `claude`, `copilot` and `opencode`                | `config.json`: `agent` of the default template in `spaceTemplates[]` (`set_space_templates`); `spaces.layout` while it is the seeded one (`set_spaces_layout`) |
| `appearance`    | Picks the theme and the color scheme                                                                  | `config.json`: `theme` (`set_theme`), `colorSchema` (`set_color_schema`)                                                                                       |
| `integrations`  | Installs hooks and the MCP entry, one action per installed agent, or says "Not now"                   | The agent's own files (below), through `hooks_install`; UI state `hooksSeen`, and `hooksOfferDismissed` on "Not now"                                           |
| `notifications` | Turns the sounds for a blocked and a done agent and the system notifications on or off                | `config.json`: `sounds.blocked`, `sounds.done` (`set_sound`); `notifications.enabled`, `.blocked`, `.error`, `.done` (`set_system_notification`); only the one switched |
| `space`         | Finishes setup, with or without opening the "New space" dialog (local directory)                      | No setting; the server stores the space the dialog creates                                                                                                     |

What `integrations` writes, exactly as `poimen integration install <agent>` does today (rc channel: the `-rc` names):

| Agent       | Hooks                                          | MCP entry                                          |
| ----------- | ---------------------------------------------- | -------------------------------------------------- |
| Claude Code | `~/.claude/settings.json`                      | `~/.claude.json`, `mcpServers.poimen`              |
| Copilot CLI | `~/.copilot/hooks/poimen-agent-state.json`     | `~/.copilot/mcp-config.json`, `mcpServers.poimen`  |
| Gemini CLI  | `~/.gemini/settings.json`                      | None                                               |

The MCP entry is skipped when the `poimen` binary is not found, and an entry of that name that is not poimen's is left untouched.

- Every step can be skipped. A step writes only on an explicit user action, at once, and only the keys above; opening or passing a step writes none of them. Closing setup reverts nothing. The hooks check of `HooksOffer` keeps recording `hooksSeen` whenever it runs, as at every start today; that is not a write of a step.
- The `agent` step changes only the template without `match`. When the user's config has none, it adds one with a name no other template uses. When the agent changes, it removes that template's `model`, which belongs to the previous harness. Other templates and `layouts[]` stay.
- How the choice takes effect: the template's agent fills only a root pane without a command of its own (`space_layout::plan`), and the seeded `spaces.layout` gives its root pane the first installed agent. So when the default template's layout is `spaces.layout` and that is a seeded one (equal to what `templates::seeded` writes for any set of the agents `claude`, `copilot` and `opencode`), the step also writes it again, seeded for the installed agents with the chosen one first: a new space starts the chosen agent in the root pane, and the other installed agents still start in their own panes.
- Any other layout (an edited `spaces.layout`, `layouts[]` `default`, a layout of the default template) is the user's and stays. When its root pane has a command, that command decides what starts there; the step says so, and the choice applies where a root pane has none.
- opencode is the built-in harness of #1518 and is detected like the other two: a look for its program on the `PATH`, as `seed_space_defaults` does; nothing is run and no network is used. Since #1382 it has hooks: `poimen-server integration install opencode` writes a plugin into opencode's plugin directory, so the `integrations` step lists it with its hooks like the other agents; it still has no MCP entry in setup.
- The `notifications` step shows the settings as they are. A configured audio file counts as on, and switching it off replaces the path with `false`, as in the settings view (the step says so). Below the sounds, four switches show and set the system notifications (all of them, when blocked, when failed, when done; `set_system_notification`, one key per switch), the last three disabled while the first is off. The step adds no setting key, plays no sound by itself and sends no notification by itself, so it makes no network call and asks for no permission.
- The finishing action of `space` closes setup first. "New space" is then the normal dialog: creating the space applies its template and layout, which may start agent panes. That is outside setup and its rule.
- The `tools` step uses the checks of `machine.check` of the local server; its hook results are shown in `integrations`. A failed or unavailable check is shown in the step and blocks nothing.

### Persisted state

In the UI state (`core/ui-state.ts`, `poimen.ui-state`), never in `config.json`:

```ts
onboarding?: {
  lastStep: "tools" | "agent" | "appearance" | "integrations" | "notifications" | "space"; // the step last shown
  closedAt?: string; // ISO 8601 time of the last close; absent: not closed yet
  outcome?: "completed" | "dismissed"; // set together with closedAt
};
```

- `completed`: closed with the finishing action of the last step (also when it opens "New space"). `dismissed`: closed any other way (close icon, Escape, backdrop, "Skip setup"). Skipping single steps does not change the outcome.
- Setup opens by itself when the loaded UI state has `onboarding` without `closedAt` (it resumes at `lastStep`), or has neither `onboarding` nor `defaultsSeeded` (a first start). This is decided from the state as loaded, before seeding sets `defaultsSeeded`.
- A setup that opened by itself writes `onboarding.lastStep` when it opens and at each step change. Quitting the app is not a close.
- An existing installation (`defaultsSeeded`, no `onboarding`) is not shown setup and gets no state.
- Unknown or invalid values are dropped when the state is parsed, as for other UI state keys; an unknown `lastStep` resumes at `tools`.

### Reopening

A command palette entry "Open Setup" and a button in the settings view open setup at any time, starting at `tools`. The steps show the current values. A setup opened by hand writes no `onboarding` state until it is closed, so quitting with it open changes nothing at the next start; closing it writes `lastStep`, `closedAt` and `outcome`.

### Relation to the existing first-run code

- **`seed_space_defaults`: kept, unchanged.** It stays silent, runs at start whether or not setup is shown, and so a user who dismisses setup still has a working layout and template. The `agent` step edits what it wrote and does not call it.
- **`core/hooks-offer.ts`: service kept, first-run offer absorbed.** The `integrations` step uses `HooksOffer` (states, install, errors); there is no second installer. In a run in which setup opened by itself, `hooks-dialog` is not shown. The step has a "Not now" action (`HooksOffer.dismiss`), the only way setup declines the offer. Leaving the step or closing setup without it records nothing, so the dialog offers what is still missing from the next start, as today. Existing installations, the return of the offer for vanished hooks and Settings › Backend › Server are unchanged.

## Consequences

- A new user sees missing tools, chooses the agent and appearance and installs the integration in one place instead of in a dialog over an unknown app. A user who passes the step without installing or "Not now" sees that dialog at the next start.
- Writing the seeded `spaces.layout` again also moves the root agent for templates with `match` and no layout of their own; their `agent` is ignored under a seeded layout today.
- Setup works offline; only the `gh` login result depends on `gh` reaching its host.
- The app needs a local `machine.check` call: the `machine_check` command serves connected remote machines only.
- The UI state gains one key. A user whose UI state is lost sees setup again.
- Implementation follows in later issues; this ADR changes no code.

## Alternatives

- **No setup flow (today).** No new surface, but gaps show up only as failures and the hooks dialog comes without context. This is the outcome if the owner rejects this ADR.
- **A feature tour.** Explains the app instead of configuring it; excluded on 2026-11-19 and still excluded.
- **Write only the template's `agent`.** The seeded layout's root command overrides it, so the choice would have no effect on a new space.
- **Remove the root command from `spaces.layout`.** The template's agent would then start, but the pane keeps the other agent's name and the chosen agent starts twice when both are installed.
- **Count leaving the `integrations` step as "Not now".** Passing a step would write UI state without an action of the user.
- **Replace `seed_space_defaults` with the `agent` step.** A dismissed setup would leave no default layout or template.
- **Remove `HooksOffer` and keep only the step.** Existing installations and vanished hooks would lose the offer.
- **Check the login with `gh auth token`.** Reads the stored login without network, but prints the secret into poimen and does not tell whether it is valid.
- **State in `config.json`.** The file holds preferences only and is exported to other computers.
