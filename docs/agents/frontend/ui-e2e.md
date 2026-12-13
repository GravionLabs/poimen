# UI end-to-end tests

Read before you add or change a test in `e2e/`, or the demo or fake backend.

- `pnpm e2e` sees what Vitest cannot: real layout, focus, keys and dialogs.
- Demo variant (`openDemo`): rich fixed data, for smoke tests of whole views and for the screenshots.
  A test ends with `expectNoFailures(page)` and `expect(errors()).toEqual([])`.
- Fake variant (`openFake`): answers only what the test gives and logs every call, for interaction tests.
  Both variants come from one build, chosen by `?backend=fake`.
- A command invoked in a view the e2e opens needs a demo answer in `src/demo/poimen/demo.ts` (`demo-answers` ratchet).
- The step helpers of `scripts/screenshots/views.mjs` are shared with the screenshots: use them through `e2e/support.ts`, never copy them.
- A dialog test follows `src/app/ui/dialog-shell/dialog-contract.ts`.
- A new screen gets a name in `SCREENS` and one `expectAccessible` call (`e2e/a11y.ts`).
  `e2e/a11y-baseline.json` only shrinks.
  The scan covers the whole page, so a violation in the sidebar shows on every screen with the sidebar.
- Out of scope: a real `poimen-server` or the built Tauri app, screenshot comparison, other browsers.
