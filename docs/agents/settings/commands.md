# Shortcuts, snippets, palette and pinned scripts

Read before you touch the Keyboard page, snippets, the palette's sources and hidden entries or pinned scripts.

## Shortcuts

- Recording listens on `window` in the capture phase, so the app's own shortcuts do not fire.
- An accelerator spells the primary modifier `CmdOrCtrl` and takes letters and punctuation from `event.code`.

## Snippets

- An `agent` snippet is offered for agent panes only and is always submitted, so `enter` is ignored.
- A `terminal` snippet for a machine that is offline is refused.
- The tab bar and split leaf menus have no snippets.

## Palette and pinned scripts

- Hidden entries and pinned scripts are keyed by repository root and live in the user config, never in the repository.
- `source` of a hidden entry is the detected entry's own source; a skill follows `sources.skills`, every other detected entry `sources.scripts`.
- Poimen commands and `commands[]` of a project cannot be hidden.
- Pinned scripts in the Scripts tab: [`frontend/agent-scripts.md`](../frontend/agent-scripts.md).
