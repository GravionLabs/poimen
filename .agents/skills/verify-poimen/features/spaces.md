# spaces

## Source

- `src/app/sidebar/**`
- `src/app/space-panel/**`
- `src/app/terminal-view/**`
- `src/app/tab-layout/**`

## Sub-features

- The sidebar lists the spaces with their panes
- A double click on a pane opens it as a pinned tab with its terminal

## How to get to it

The start page after Launch: the sidebar shows the demo spaces (`billing-api` first).

## Driving it

1. The app is ready → the sidebar shows `billing-api`.
2. Double-click the pane `shell` → the app asks the backend to open its terminal (`open_terminal`) and shows the pane.

```powershell
@'
export default async (page, { ready, openPane, shot }) => {
  await ready(page);
  await shot("sidebar");
  await openPane(page, "shell");
  await page.waitForFunction(() => (window.__demoCalls ?? []).some((c) => c.command === "open_terminal"));
  await shot("pane");
};
'@ | Set-Content 'tmp/verify-poimen/steps-spaces.mjs'
node .agents/skills/verify-poimen/drive.mjs tmp/verify-poimen/steps-spaces.mjs
if ($LASTEXITCODE) { throw "spaces: drive failed (exit $LASTEXITCODE)" }
```

## Gotchas

- A terminal is a canvas: wait with `terminalShows(page, <id>)` for its screen, never look for its text.
- A focused terminal keeps the keyboard: focus a button outside it (`Settings`) before a shortcut, as `e2e/multi-repo-space.spec.ts` does.
