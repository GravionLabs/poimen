// The accessibility scan itself (#1920), on a fixture page with one violation: a button without a name.
import { expect, test } from "@playwright/test";
import {
  compare,
  expectAccessible,
  faintControls,
  SCREENS,
  violations,
  type Baseline,
} from "./a11y";
import baseline from "./a11y-baseline.json" with { type: "json" };

const PAGE = `<!doctype html><html lang="en"><head><title>Fixture</title></head>
<body><main><h1>Fixture</h1><button></button></main></body></html>`;

const KEY = "fixture:button-name";

test("finds a control without an accessible name and compares it with the baseline", async ({
  page,
}) => {
  await page.setContent(PAGE);
  const found = await violations(page);
  expect(found.map((v) => [v.id, v.targets])).toEqual([["button-name", ["button"]]]);
  const problems = (known: Baseline) => compare("fixture", "light", found, known);

  expect(problems({})).toEqual([expect.stringContaining(`new: ${KEY} (light): 1 elements`)]);
  expect(problems({ [KEY]: { light: 1 } })).toEqual([]);
  // Another theme's or screen's entry allows nothing here.
  expect(problems({ [KEY]: { dark: 1 }, "other:button-name": { light: 1 } })).toEqual([
    expect.stringContaining(`new: ${KEY}`),
  ]);
  expect(problems({ [KEY]: { light: 2 } })).toEqual([
    expect.stringContaining(`stale: ${KEY} (light): 1 elements, baseline 2`),
  ]);
  expect(compare("fixture", "light", [], { [KEY]: { light: 1 } })).toEqual([
    expect.stringContaining(`stale: ${KEY} (light): 0 elements, baseline 1`),
  ]);
});

// The border of a control, which axe does not measure (#2810): a color of a control set on purpose fails.
test("finds a control whose color hides it, and measures what the app can show", async ({
  page,
}) => {
  const button = (border: string): string =>
    `<!doctype html><html lang="en"><head><title>Fixture</title></head><body style="background:#fff">
<button style="border:1px solid ${border};background:#fff;color:#000">Save</button></body></html>`;

  await page.setContent(button("#000"));
  expect(await faintControls(page)).toEqual([]);

  await page.setContent(button("#eee"));
  const found = await faintControls(page);
  expect(found.map((v) => v.id)).toEqual(["control-contrast"]);
  expect(compare("fixture", "light", found, {})).toEqual([
    expect.stringContaining("new: fixture:control-contrast (light): 1 elements, baseline 0"),
  ]);
});

test("refuses to scan in a test without the tag of the dark theme", async ({ page }) => {
  await expect(expectAccessible(page, "sidebar")).rejects.toThrow("carries the tag @theme");
});

test("every baseline entry has a reason", () => {
  const without = Object.entries(baseline).filter(([, entry]) => !entry.reason.trim());
  expect(without.map(([key]) => key)).toEqual([]);
});

test("every baseline entry belongs to a scanned screen", () => {
  const screens: readonly string[] = SCREENS;
  expect(Object.keys(baseline).filter((key) => !screens.includes(key.split(":")[0]))).toEqual([]);
});
