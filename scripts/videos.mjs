// The videos of the site (#2012): `pnpm videos:app` records the tour of `scripts/videos/app-tour.mjs` on the
// demo backend (the setup and server of the screenshots, `scripts/browser/playwright.mjs`) and writes
// `site/public/videos/app-tour.webm`, `.mp4` and `.gif`. The folder is git-ignored: the Pages build renders
// it (#2014). The clock is fixed as in the screenshots, motion is not reduced, so status changes animate.
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { TARGETS, withBrowser } from "./browser/playwright.mjs";
import { TIME, VIEWPORT, baseUi } from "./screenshots/views.mjs";
import { TOUR } from "./videos/app-tour.mjs";
import { checkFiles } from "./videos/budget.mjs";
import { encodeAll, requireFfmpeg } from "./videos/ffmpeg.mjs";

const UI_STATE_KEY = "poimen.ui-state";
const OUT = resolve("site/public/videos");

async function recordApp(raw) {
  return withBrowser(TARGETS.demo, async ({ open }) => {
    const opened = Date.now();
    const page = await open("/", "dark", VIEWPORT, {
      time: Date.parse(TIME),
      storage: { [UI_STATE_KEY]: baseUi({}) },
      recordVideo: { dir: raw, size: VIEWPORT },
    });
    page.setDefaultTimeout(15_000);
    let start = 0;
    try {
      for (const [i, step] of TOUR.entries()) {
        try {
          await step.run(page);
        } catch (err) {
          throw new Error(`tour step "${step.name}": ${err.message.split("\n")[0]}`);
        }
        // The video starts with the first step on screen, not with the blank page before it.
        if (i === 0) {
          await page.evaluate(() => document.fonts.ready);
          start = (Date.now() - opened) / 1000;
        }
        // The tour is watched: each step stays on screen for its time.
        await page.waitForTimeout(step.hold);
      }
      const missing = await page.evaluate(() => window.__demoFailures ?? []);
      if (missing.length) throw new Error(`no demo answer for ${[...new Set(missing)].join(", ")}`);
    } finally {
      await page.context().close();
    }
    return { file: await page.video().path(), start };
  });
}

async function main() {
  const which = process.argv[2];
  if (which !== "app") {
    console.error("usage: node scripts/videos.mjs app");
    return 2;
  }
  requireFfmpeg();
  const raw = mkdtempSync(join(tmpdir(), "poimen-video-"));
  try {
    const { file, start } = await recordApp(raw);
    mkdirSync(OUT, { recursive: true });
    const files = await encodeAll(file, OUT, "app-tour", start);
    for (const f of files) console.log(f);
    const over = checkFiles(files);
    if (over.length) {
      console.error(`\nover budget:\n- ${over.join("\n- ")}`);
      return 1;
    }
    return 0;
  } finally {
    rmSync(raw, { recursive: true, force: true });
  }
}

main().then(
  (code) => process.exit(code),
  (err) => {
    console.error(err.message);
    process.exit(1);
  },
);
