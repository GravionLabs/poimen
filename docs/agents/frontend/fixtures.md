# Component fixtures and screenshots

Read before you touch the markup or CSS of a component with fixtures, a screenshot script or the app tour video.

- `pnpm fixtures:list` and `pnpm fixtures:shot <id>` (or `--all`) show a presentational component without Tauri, light and dark, in `tmp/shots/`.
  Read the PNGs before you start the Tauri app.
  It is not a test and checks nothing.
- A fixture file `<component>.fixtures.ts` is added to `src/fixtures/registry.ts`.
  Its names are states ("danger", "overflow").
  A component that needs the backend gets no fixture; use fixed inputs and stubbed services.
- Screenshot scripts share the Playwright setup in `scripts/browser/playwright.mjs`; do not add a second one.

## App tour video

- `pnpm videos:app` records the steps of `scripts/videos/app-tour.mjs` on the demo serve of the screenshots and encodes them with ffmpeg into the git-ignored `videos` folder of `site/public/` (rendered by the Pages build; `scripts/videos/ci-setup.sh` installs ffmpeg and Chromium there).
- A status change needs the demo snapshot changed with the event (`setStatus`): the store re-reads the snapshot 80 ms after `terminal.agent_status_changed`, and the static answer would turn the status back.
- `t1` cannot be shown as done: its demo run is running and links it, so `effectiveStatus` keeps it working, as in the app.
- The clock stays fixed, but motion is not reduced, or the status changes do not animate.
- Hold times are real waits on purpose: the tour is watched.
  Keep the files under the budget of `scripts/videos/budget.mjs` (the GIF is the largest, about 3.3 MB of 6 MB for 25 s).
