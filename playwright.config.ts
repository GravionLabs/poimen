// UI end-to-end tests (#1156): the Angular app in headless Chromium against the demo build (`ng run
// poimen:serve:demo`, #1109), with a fixed clock (`e2e/support.ts`) and reduced motion: all in the light theme, and in
// the dark theme those tagged `@theme`, or all with `POIMEN_E2E_ALL_THEMES` set, as before a release (#2767).
// `pnpm e2e` runs them; a test opens the demo backend (fixed data) or the fake one (`e2e/support.ts`).
import { defineConfig } from "@playwright/test";

// `POIMEN_DEMO_PORT` moves it when another app's demo server holds 1422 (as `pnpm screenshots`).
const PORT = Number(process.env["POIMEN_DEMO_PORT"] ?? 1422);

// Set (to anything but the empty string), the dark theme runs every test, not only the tagged ones.
const ALL_THEMES = !!process.env["POIMEN_E2E_ALL_THEMES"];

const use = {
  baseURL: `http://localhost:${PORT}`,
  viewport: { width: 1280, height: 800 },
  reducedMotion: "reduce" as const,
  // A trace of every test slows the run down: in CI only the retry of a failed test records one.
  trace: process.env["CI"] ? ("on-first-retry" as const) : ("retain-on-failure" as const),
};

export default defineConfig({
  testDir: "e2e",
  outputDir: "tmp/e2e/results",
  reporter: process.env["CI"]
    ? [["list"], ["html", { outputFolder: "tmp/e2e/report", open: "never" }]]
    : [["list"]],
  forbidOnly: !!process.env["CI"],
  retries: process.env["CI"] ? 1 : 0,
  timeout: 30_000,
  expect: { timeout: 10_000 },
  webServer: {
    command: `pnpm exec ng run poimen:serve:demo --port ${PORT}`,
    url: `http://localhost:${PORT}/`,
    reuseExistingServer: !process.env["CI"],
    timeout: 180_000,
  },
  projects: [
    { name: "light", use: { ...use, colorScheme: "light" } },
    {
      name: "dark",
      use: { ...use, colorScheme: "dark" },
      ...(ALL_THEMES ? {} : { grep: /@theme/ }),
    },
  ],
});
