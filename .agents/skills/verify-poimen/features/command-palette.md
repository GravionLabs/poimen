# command-palette

## Source

- `src/app/command-palette/**`
- `src/app/jump-palette/**`

## Sub-features

- Open with Ctrl+Shift+P (Cmd+Shift+P on macOS), filter the commands, close with Escape

## How to get to it

The shortcut `ControlOrMeta+Shift+P` anywhere outside a focused terminal.

## Driving it

1. The app is ready → the sidebar shows `billing-api`.
2. Press `ControlOrMeta+Shift+P` → the palette lists `Close Tab`.
3. Press `Escape` → the palette is gone.

```powershell
@'
export default async (page, { ready, shot }) => {
  await ready(page);
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.getByText("Close Tab").first().waitFor();
  await shot("open");
  await page.keyboard.press("Escape");
  await page.getByText("Close Tab").first().waitFor({ state: "hidden" });
  await shot("closed");
};
'@ | Set-Content 'tmp/verify-poimen/steps-command-palette.mjs'
node .agents/skills/verify-poimen/drive.mjs tmp/verify-poimen/steps-command-palette.mjs
if ($LASTEXITCODE) { throw "command-palette: drive failed (exit $LASTEXITCODE)" }
```

## Gotchas

- With a terminal focused the shortcut goes to the terminal: focus a button outside it first (`page.getByRole("button", { name: "Settings", exact: true }).first().focus()`, as `e2e/multi-repo-space.spec.ts`).
