# Component fixtures and screenshots

Read before you touch the markup or CSS of a component with fixtures, or a screenshot script.

- `pnpm fixtures:list` and `pnpm fixtures:shot <id>` (or `--all`) show a presentational component without Tauri, light and dark, in `tmp/shots/`.
  Read the PNGs before you start the Tauri app.
  It is not a test and checks nothing.
- A fixture file `<component>.fixtures.ts` is added to `src/fixtures/registry.ts`.
  Its names are states ("danger", "overflow").
  A component that needs the backend gets no fixture; use fixed inputs and stubbed services.
- Screenshot scripts share the Playwright setup in `scripts/browser/playwright.mjs`; do not add a second one.
