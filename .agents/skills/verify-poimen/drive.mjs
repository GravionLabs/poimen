// Drives the poimen demo build like a user (skill verify-poimen): opens the app as `openDemo` of the e2e
// tests does, runs the steps module given as the argument and fails on a page error, a console.error or a
// command the demo backend could not answer. Uses the repository's Playwright and the step helpers of the
// screenshots (`scripts/screenshots/views.mjs`), no harness of its own.
// Usage, from the repository root after Launch: node .agents/skills/verify-poimen/drive.mjs <steps.mjs>
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { chromium } from "playwright";
import * as views from "../../../scripts/screenshots/views.mjs";

const stepsFile = process.argv[2];
if (!stepsFile) {
  console.error("usage: node .agents/skills/verify-poimen/drive.mjs <steps.mjs>");
  process.exit(64);
}
const run = resolve("tmp/verify-poimen");
const { port } = JSON.parse(readFileSync(`${run}/process.json`, "utf8"));
const out = `${run}/drive`;
mkdirSync(out, { recursive: true });
const name = basename(stepsFile, ".mjs");

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: views.VIEWPORT, reducedMotion: "reduce" });
const errors = [];
page.on("pageerror", (err) => errors.push(`pageerror: ${err.message}`));
page.on("console", (msg) => {
  if (msg.type() === "error") errors.push(`console.error: ${msg.text()}`);
});
await page.clock.setFixedTime(Date.parse(views.TIME));
// the saved UI state of the e2e tests: not a first start, a wider sidebar
await page.addInitScript(() => {
  if (!localStorage.getItem("poimen.ui-state")) {
    localStorage.setItem("poimen.ui-state", JSON.stringify({ sidebarWidth: 340, defaultsSeeded: true }));
  }
});

let failed;
try {
  await page.goto(`http://localhost:${port}/`);
  const steps = (await import(pathToFileURL(resolve(stepsFile)).href)).default;
  const shot = (label) => page.screenshot({ path: `${out}/${name}-${label}.png` });
  await steps(page, { ...views, shot });
} catch (err) {
  failed = String(err?.message ?? err);
  await page.screenshot({ path: `${out}/${name}-failed.png` }).catch(() => {});
}
const report = await page
  .evaluate(() => ({ failures: window.__demoFailures ?? [], calls: (window.__demoCalls ?? []).map((c) => c.command) }))
  .catch(() => ({ failures: [], calls: [] }));
await browser.close();

const result = { steps: name, ok: !failed && errors.length === 0 && report.failures.length === 0, failed, errors, ...report };
writeFileSync(`${out}/${name}-report.json`, `${JSON.stringify(result, null, 2)}\n`);
console.log(`${result.ok ? "ok" : "FAILED"}: ${name}${failed ? ` (${failed})` : ""}`);
for (const line of [...errors, ...report.failures.map((f) => `unanswered command: ${f}`)]) console.log(`  ${line}`);
process.exit(result.ok ? 0 : 1);
