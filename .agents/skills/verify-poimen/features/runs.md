# runs

## Source

- `src/app/deliver/**`
- `src/app/core/activity-items.ts`

## Sub-features

- The Runs view lists the delivery runs and their tasks
- Run controls and the schedule of runs

## How to get to it

The activity bar button `Runs`.

## Driving it

1. The app is ready → the sidebar shows `billing-api`.
2. Click `Runs` → the view lists the demo run `Writing the demo backend`.

```powershell
@'
export default async (page, { ready, button, shot }) => {
  await ready(page);
  await button(page, "Runs").click();
  await page.getByText("Writing the demo backend").first().waitFor();
  await shot("runs");
};
'@ | Set-Content 'tmp/verify-poimen/steps-runs.mjs'
node .agents/skills/verify-poimen/drive.mjs tmp/verify-poimen/steps-runs.mjs
if ($LASTEXITCODE) { throw "runs: drive failed (exit $LASTEXITCODE)" }
```

## Gotchas

- The runs and their times come from `src/demo/poimen/`, counted back from the fixed clock: a new field of a run needs demo data, or the view shows it empty.
