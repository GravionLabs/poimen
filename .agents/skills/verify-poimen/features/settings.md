# settings

## Source

- `src/app/settings-view/**`
- `src/app/themes/**`

## Sub-features

- Appearance: the color scheme
- Accounts, the other sections of the settings view

## How to get to it

The activity bar button `Settings`.

## Driving it

1. The app is ready → the sidebar shows `billing-api`.
2. Click `Settings` → the view shows `Color scheme`.

```powershell
@'
export default async (page, { ready, button, shot }) => {
  await ready(page);
  await button(page, "Settings").click();
  await page.getByText("Color scheme").first().waitFor();
  await shot("settings");
};
'@ | Set-Content 'tmp/verify-poimen/steps-settings.mjs'
node .agents/skills/verify-poimen/drive.mjs tmp/verify-poimen/steps-settings.mjs
if ($LASTEXITCODE) { throw "settings: drive failed (exit $LASTEXITCODE)" }
```

## Gotchas

- A setting the user changes is saved by the demo backend only for this page: a reload starts from the demo settings again.
