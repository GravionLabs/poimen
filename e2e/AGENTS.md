# UI end-to-end tests (`e2e`)

- Set `POIMEN_DEMO_PORT` to a free port for a local run: without it the run reuses whatever answers on port 1422, also the demo server of another checkout.
- A write that a flow needs changes the state of the demo (`src/demo/poimen/`): an answer that returns nothing and changes nothing lets the test pass without showing that the flow works.
- End a test with `await expectNoFailures(page)` and `expect(errors()).toEqual([])`.
- Give a test whose result depends on the theme (a check of colors or of contrast) `{ tag: "@theme" }`: the dark theme runs only the tagged tests.
- A new screen gets a name in `SCREENS` (`e2e/a11y.ts`) and one `expectAccessible` call.
