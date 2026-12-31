# UI end-to-end tests

Read before you add or change a test in `e2e/`, or the demo or fake backend.

- `pnpm e2e` sees what Vitest cannot: real layout, focus, keys and dialogs.
- Every test runs in the light theme.
  A test whose result depends on the theme (an accessibility scan, whose contrast rule does, or a check of colors) gets `{ tag: "@theme" }`; `expectAccessible` fails without it.
  The dark theme runs only the tagged tests.
- Before a release, after the merge into `main` and before anything is published, every test runs in both themes: `release.yml` asks `ci.yml` for it (input `all-themes`), an rc or beta dispatch too.
  Pull requests, the release pull request and pushes to `release/next` do not, so a dark-only fault of an untagged test shows first there.
  Locally: `POIMEN_E2E_ALL_THEMES=1 pnpm e2e`.
- Demo variant (`openDemo`): rich fixed data, for smoke tests of whole views, the write flows and the screenshots.
  A write a flow needs keeps its result until the page reloads (the `-state.ts` files of `src/demo/poimen/`): an answer that returns nothing and changes nothing lets the flow pass without showing it works.
  A test ends with `expectNoFailures(page)` and `expect(errors()).toEqual([])`.
- Fake variant (`openFake`): answers only what the test gives and logs every call, for interaction tests.
  Both variants come from one build, chosen by `?backend=fake`.
- A command invoked in a view the e2e opens needs a demo answer in `src/demo/poimen/demo.ts` (`demo-answers` ratchet).
- The step helpers of `scripts/screenshots/views.mjs` are shared with the screenshots: use them through `e2e/support.ts`, never copy them.
- A layout or visual bug of a main view is pinned by a rule of `e2e/layout-invariants.spec.ts`, not by a geometry spec of its own.
- On a Mac, `ControlOrMeta` presses Cmd and the demo build matches it in the webview (no native menu there), so the run covers the Cmd chords, not the Ctrl chords CI runs, and not the native menu of the app.
- A local run reuses whatever serves port 1422, so another checkout's demo server makes every test time out waiting for the spaces; set `POIMEN_DEMO_PORT`.
- A dialog test follows `src/app/ui/dialog-shell/dialog-contract.ts`.
- A new screen gets a name in `SCREENS` and one `expectAccessible` call (`e2e/a11y.ts`).
  `e2e/a11y-baseline.json` only shrinks, and each entry has a `reason`; the style guide says how the contrast of controls is checked.
  The scan covers the whole page, so a violation in the sidebar shows on every screen with the sidebar.
- `e2e/csp.spec.ts` serves the policy of `src-tauri/tauri.conf.json` to the demo: a view that needs a new source fails there.
  It cannot see the built app, where Tauri adds nonces to the policy: `style-src` is kept from that (`dangerousDisableAssetCspModification`), because a nonce turns `'unsafe-inline'` off, and `inlineCritical` is off, because it puts inline code into `index.html`.
- Out of scope: a real `poimen-server` or the built Tauri app, screenshot comparison, other browsers.
