---
name: verify-poimen
description: 'Launch the poimen UI on its demo backend, check it is healthy, drive it like a user in headless Chromium, capture screenshots and clean up. Use to verify a change in the running poimen app, "verify poimen", "does <feature> work".'
---

Proves behavior of the poimen UI in the running app. Run the sections in order from the repository root; Cleanup runs also after a failure. The features and how to drive each one: `features/README.md` (read the file of the feature you verify).

The app runs as the demo build (`ng run poimen:serve:demo`): the Angular UI with `src/demo/tauri.demo.ts` in place of Tauri, answering every backend command from the canned data of `src/demo/poimen/`. This proves the UI, not the Rust backend in `src-tauri/` (the variants: `docs/agents/frontend.md`, "UI end-to-end tests").

## Launch

Needs Node.js and pnpm; installs the dependencies and Playwright's Chromium when missing. `POIMEN_DEMO_PORT` (default 1422, as `pnpm e2e` and `pnpm screenshots`) moves the server; Launch refuses a port that already answers, because that server is not this run's.

```powershell
$run = 'tmp/verify-poimen'
if (Test-Path "$run/process.json") { throw "a run is active: run Cleanup first ($run)" }
$port = [int]($env:POIMEN_DEMO_PORT ?? 1422)
$busy = $true
try { $null = Invoke-WebRequest "http://localhost:$port/" -TimeoutSec 2 } catch { $busy = $_.Exception -isnot [System.Net.Http.HttpRequestException] }
if ($busy) { throw "port $port already answers: set POIMEN_DEMO_PORT to a free port" }
if (-not (Test-Path node_modules)) { pnpm install --frozen-lockfile; if ($LASTEXITCODE) { throw 'pnpm install failed' } }
pnpm exec playwright install chromium
if ($LASTEXITCODE) { throw 'playwright install chromium failed' }
New-Item -ItemType Directory -Force $run | Out-Null
# on Linux and macOS the shell writes the logs: a redirect of Start-Process is a pipe of this pwsh and ends the server with it
$p = if ($IsWindows) {
  Start-Process pnpm -ArgumentList 'exec', 'ng', 'run', 'poimen:serve:demo', '--port', "$port" -PassThru -RedirectStandardOutput "$run/out.log" -RedirectStandardError "$run/err.log"
} else {
  Start-Process sh -ArgumentList "-c `"exec pnpm exec ng run poimen:serve:demo --port $port >$run/out.log 2>$run/err.log`"" -PassThru
}
@{ id = $p.Id; start = $p.StartTime.Ticks; port = $port } | ConvertTo-Json | Set-Content "$run/process.json"
"launched pid $($p.Id) on port $port"
```

## Doctor

Read-only: the server process of this run is alive and the app page answers. The first compile takes up to two minutes.

```powershell
$state = Get-Content 'tmp/verify-poimen/process.json' -Raw | ConvertFrom-Json
$deadline = (Get-Date).AddSeconds(180)
while ($true) {
  if (-not (Get-Process -Id $state.id -ErrorAction SilentlyContinue)) { throw "the demo server (pid $($state.id)) exited: see tmp/verify-poimen/err.log" }
  try {
    $page = Invoke-WebRequest "http://localhost:$($state.port)/" -TimeoutSec 5
    if ($page.Content -notmatch '<app-root') { throw 'the page has no <app-root>' }
    break
  } catch {
    if ((Get-Date) -gt $deadline) { throw "poimen is not healthy on port $($state.port): $_" }
    Start-Sleep -Seconds 2
  }
}
"healthy: http://localhost:$($state.port)/"
```

## Drive

`drive.mjs` of this skill opens the app in headless Chromium as the e2e tests do (`e2e/support.ts`, `openDemo`: the fixed clock `TIME`, a seeded UI state, 1280×800, reduced motion), runs a steps module and fails on a page error, a `console.error` or a command the demo backend could not answer (`window.__demoFailures`). A steps module exports `default async (page, helpers)`; `helpers` are the step helpers of `scripts/screenshots/views.mjs` (`ready`, `button`, `openPane`, `terminalShows`, …) plus `shot(name)`, a screenshot into the run folder. Steps act as a user does: role, label or visible text, never internal functions; wait on conditions, never on time.

To verify a change that no feature file covers, write its steps the same way:

```powershell
@'
export default async (page, { ready, shot }) => {
  await ready(page);
  await shot("start");
};
'@ | Set-Content 'tmp/verify-poimen/steps-change.mjs'
node .agents/skills/verify-poimen/drive.mjs tmp/verify-poimen/steps-change.mjs
if ($LASTEXITCODE) { throw "drive failed (exit $LASTEXITCODE)" }
```

## Evidence

The screenshots of the drives, their `report.json` (errors, demo failures, the backend calls) and the server logs, copied to a folder of the repository's git-ignored `tmp/` that Cleanup keeps. The demo data holds no secret or personal data.

```powershell
$run = 'tmp/verify-poimen'
$evidence = "tmp/verify-poimen-evidence/$(Get-Date -Format yyyyMMdd-HHmmss)"
New-Item -ItemType Directory -Force $evidence | Out-Null
Copy-Item "$run/*.log" $evidence
if (Test-Path "$run/drive") { Copy-Item "$run/drive/*" $evidence }
Get-ChildItem $evidence | Format-Table Name, Length
"evidence: $((Resolve-Path $evidence).Path)"
```

## Cleanup

Stops only the server Launch started (its process tree, by id and start time) and removes the run folder, never the evidence.

```powershell
$run = 'tmp/verify-poimen'
if (Test-Path "$run/process.json") {
  $state = Get-Content "$run/process.json" -Raw | ConvertFrom-Json
  $p = Get-Process -Id $state.id -ErrorAction SilentlyContinue
  # the start time guards against a reused process id; on Linux .NET reads it with a jitter of a millisecond
  if ($p -and [math]::Abs($p.StartTime.Ticks - $state.start) -lt [TimeSpan]::TicksPerSecond) { $p.Kill($true); $p.WaitForExit() }
}
Remove-Item $run -Recurse -Force -ErrorAction SilentlyContinue
```
