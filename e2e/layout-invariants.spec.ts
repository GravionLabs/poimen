// Layout rules of the main views (#2134), which jsdom cannot measure. Both projects run them, so each
// view is checked light and dark, without a color scheme and with one. A view that breaks a rule gets
// a [Bug] issue and, until that is fixed, a named exception with the reason here.
import { expect, test, type Locator, type Page } from "@playwright/test";
import {
  button,
  contrasts,
  cutProblems,
  expectNoFailures,
  gapProblems,
  heightProblems,
  openDemo,
  openPane,
  ready,
  strayItems,
  terminalShows,
} from "./support";

const SIZES = [
  { width: 1000, height: 700 },
  { width: 1600, height: 900 },
];

/** A bundled scheme per theme; the default look (no scheme) is what the app starts with. */
const SCHEMES = { light: "rose-pine-dawn", dark: "tokyo-night" };

/** A filled primary button: no other severity, not outlined, a text button or a link. */
const PRIMARY = `.hx-button:not(.hx-button-secondary, .hx-button-success, .hx-button-info,
  .hx-button-warn, .hx-button-help, .hx-button-danger, .hx-button-contrast, .hx-button-outlined,
  .hx-button-text, .hx-button-link)`;

interface View {
  name: string;
  /** More saved UI state. */
  state?: object;
  open: (page: Page) => Promise<void>;
  /** The headers, card heads and toolbars of the view; each selector has to find one. */
  rows: string[];
  /** Where cut texts are looked for. */
  root: string;
}

async function openClaude(page: Page): Promise<void> {
  await openPane(page, "claude");
  await terminalShows(page, "t1", "t2");
}

const VIEWS: View[] = [
  {
    name: "sidebar with space cards",
    open: async () => {},
    rows: [
      "app-sidebar > .head",
      "app-space-card header.head",
      "app-space-card header.head .title",
      "app-space-card .details-main",
    ],
    root: "app-sidebar",
  },
  {
    name: "status bar",
    open: openClaude,
    rows: ["app-status-bar hx-status-bar", "app-status-bar .hx-status-control"],
    root: "app-status-bar",
  },
  {
    name: "tab heads",
    open: openClaude,
    rows: ["app-tab-bar .tab", "app-tab-head"],
    root: "app-tab-bar",
  },
  {
    name: "Changes header",
    open: async (page) => {
      await openClaude(page);
      await page.getByText("Spaces", { exact: true }).first().click();
      await page.keyboard.press("ControlOrMeta+Shift+P");
      await page.locator("app-command-palette").getByRole("combobox").fill("Show Changes");
      await page.keyboard.press("Enter");
      await page
        .locator("app-changes-view .cm-content")
        .getByText("configurations")
        .first()
        .waitFor();
    },
    rows: [
      "app-changes-view header",
      "app-changes-view header .base",
      "app-changes-view header .totals",
      "app-changes-view header .classes",
    ],
    root: "app-changes-view",
  },
  {
    name: "file tree",
    state: { spacePanel: { open: true, width: 260 } },
    open: async (page) => {
      await openClaude(page);
      await page.locator("app-file-tree").getByText("angular.json").waitFor();
    },
    rows: ["app-file-tree .bar", "app-file-tree .entry"],
    root: "app-space-panel",
  },
  {
    name: "script editor",
    open: async (page) => {
      await openClaude(page);
      await button(page, "Scripts").click();
      await page
        .locator("app-scripts-view")
        .getByRole("button", { name: "review" })
        .first()
        .click();
      await page.locator("app-script-editor .toolbar").waitFor();
    },
    rows: ["app-script-editor .toolbar", "app-script-editor .row"],
    root: "app-script-editor",
  },
  {
    name: "settings page",
    open: async (page) => {
      await button(page, "Settings").click();
      await page.getByText("Machines", { exact: true }).first().click();
      await page.getByText("build-box").first().waitFor();
    },
    rows: [
      "app-machines-page .toolbar",
      "app-machines-page .row-item",
      "app-machines-page .row-item .actions",
    ],
    root: "app-settings-view",
  },
];

/** Puts a color scheme on, as an edit of config.json does. */
async function applyScheme(page: Page): Promise<void> {
  await page.evaluate(async (colorSchema) => {
    const settings = await window.__demo!.invoke<object>("get_settings");
    window.__demo!.emit("settings", { ...settings, colorSchema });
  }, SCHEMES);
  await expect
    .poll(() =>
      page.evaluate(() => document.documentElement.style.getPropertyValue("--app-action")),
    )
    .not.toBe("");
}

/** Every rule on the open view; each problem names what is wrong. */
async function problems(page: Page, view: View): Promise<string[]> {
  const found: string[] = [];
  for (const selector of view.rows) {
    const rows = page.locator(selector);
    await expect(rows.first(), selector).toBeAttached();
    found.push(...(await gapProblems(rows)), ...(await heightProblems(rows)));
  }
  found.push(...(await cutProblems(page, page.locator(view.root))));
  for (const { label, ratio } of await contrasts(page.locator(PRIMARY))) {
    if (ratio < 3) found.push(`primary button "${label}" has a contrast of ${ratio.toFixed(2)}`);
  }
  return [...new Set(found)];
}

test.describe("sidebar head at a low window", () => {
  test.use({ viewport: { width: 1280, height: 520 } });

  test("the head and the filter stay while the list scrolls to its end", async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    const list = page.locator("app-sidebar .list");
    expect(await list.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
    const head = (await page.locator("app-sidebar > .head").boundingBox())!;
    const filter = (await page.locator("app-sidebar .filter").boundingBox())!;

    await list.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    expect(await list.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    expect((await page.locator("app-sidebar > .head").boundingBox())!.y).toBe(head.y);
    expect((await page.locator("app-sidebar .filter").boundingBox())!.y).toBe(filter.y);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });
});

// The shell gives way in a narrow window (#2309): the panel to its rail, then the sidebar.
test("the page fits the window from the minimum size up and gives the layout back", async ({
  page,
}) => {
  const errors = await openDemo(page, {
    spacePanel: { open: true, width: 260 },
  });
  await page.setViewportSize({ width: 720, height: 480 });
  await ready(page);
  await openClaude(page);
  const rail = page.locator(".hx-activity-bar-end");
  const panel = page.locator("app-space-panel");
  const sidebar = page.locator(".hx-app-shell-sidebar");

  for (const size of [
    { width: 720, height: 480 },
    { width: 800, height: 600 },
    { width: 1024, height: 700 },
  ]) {
    await page.setViewportSize(size);
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth), `${size.width}`)
      .toBeLessThanOrEqual(size.width);
    const box = (await rail.boundingBox())!;
    expect(box.x + box.width, `rail at ${size.width}`).toBeLessThanOrEqual(size.width);
    // The bar settles one density level per render.
    const bar = page.locator("app-status-bar hx-status-bar");
    await expect.poll(() => gapProblems(bar.locator(".hx-status-group"), 0)).toEqual([]);
    await expect.poll(() => strayItems(bar)).toBe(0);
  }

  await page.setViewportSize({ width: 720, height: 480 });
  await expect(panel).toHaveCount(0);
  await expect.poll(async () => (await sidebar.boundingBox())!.width).toBeLessThan(340);

  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(panel).toBeVisible();
  await expect.poll(async () => (await sidebar.boundingBox())!.width).toBe(340);
  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});

// The title is the last thing a row of the GitHub view gives up (#2423).
test("issue and pull request titles stay visible in small windows", async ({ page }) => {
  const errors = await openDemo(page);
  await ready(page);
  await button(page, "GitHub").click();
  const view = page.locator("app-github-view");
  const tabs = [
    { id: "pulls", title: view.locator("tr.row td.c-title").first() },
    {
      id: "issues",
      title: view.locator("app-github-issues .row .title").first(),
    },
  ];

  for (const { id, title } of tabs) {
    await view.locator(`[data-page="${id}"]`).click();
    for (const size of [
      { width: 900, height: 600 },
      { width: 720, height: 480 },
    ]) {
      await page.setViewportSize(size);
      const at = `${id} at ${size.width}×${size.height}`;
      await expect(title, at).toBeVisible();
      await title.scrollIntoViewIfNeeded();
      await expect(title, at).toBeInViewport({ ratio: 1 });
      expect((await title.boundingBox())!.width, at).toBeGreaterThanOrEqual(120);
    }
  }
  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});

/**
 * What of the open settings page is out of reach: the page does not scroll to its end, or a text or
 * an element sticks out sideways. A command block scrolls by itself.
 */
const settingsProblems = (view: Locator): Promise<string[]> =>
  view.evaluate((root) => {
    const scroller = root.querySelector(".hx-settings-scroll")!;
    const heading = root.querySelector(".hx-settings-header h1")!;
    const found: string[] = [];
    for (const area of [scroller, heading]) {
      if (area.scrollWidth > area.clientWidth) {
        found.push(`${area.className || area.localName} overflows sideways`);
      }
    }
    scroller.scrollTop = scroller.scrollHeight;
    if (scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight > 1) {
      found.push("the page does not scroll to its end");
    }
    const { left, right } = scroller.getBoundingClientRect();
    const walker = document.createTreeWalker(scroller, NodeFilter.SHOW_ELEMENT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const element = node as Element;
      // Hidden from view only (a table head), or inside a block that scrolls.
      if (element.closest("thead, pre > *, .sr-only")) continue;
      const box = element.getBoundingClientRect();
      if (box.width > 1 && (box.right > right + 0.5 || box.left < left - 0.5)) {
        found.push(`${element.localName}.${element.className} sticks out`);
      }
    }
    scroller.scrollTop = 0;
    return found;
  });

// A narrow settings view shows one column (#2454).
for (const size of [
  { width: 900, height: 600 },
  { width: 720, height: 480 },
]) {
  test(`every settings page fits at ${size.width}×${size.height}`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize(size);
    const errors = await openDemo(page);
    await ready(page);
    await button(page, "Settings").click();
    const view = page.locator("app-settings-view");
    const rows = view.locator(".hx-settings-list button");
    const back = view.getByRole("button", { name: "All settings" });
    const search = view.getByRole("searchbox", { name: "Search settings" });
    await expect(rows.first()).toBeVisible();

    const count = await rows.count();
    expect(count).toBeGreaterThan(20);
    for (let i = 0; i < count; i++) {
      const name = (await rows.nth(i).textContent())!.trim();
      await rows.nth(i).focus();
      await page.keyboard.press("Enter");
      await expect(back, name).toBeFocused();
      // Some pages read their data after they open.
      await expect.poll(() => settingsProblems(view), name).toEqual([]);
      if (name === "Templates") {
        await view.getByRole("button", { name: "Add default" }).click();
        await expect(view.locator(".template-form")).toBeVisible();
        await expect.poll(() => settingsProblems(view), "Add default").toEqual([]);
        await back.focus();
      }
      await page.keyboard.press("Enter");
      await expect(search, name).toBeFocused();
    }
    expect(errors()).toEqual([]);
  });
}

// The width of the view decides, not that of the window (#2454).
test("the settings view follows its own width in both directions", async ({ page }) => {
  const errors = await openDemo(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await ready(page);
  await button(page, "Settings").click();
  const view = page.locator("app-settings-view");
  const tree = view.getByRole("tree");
  await view.getByRole("treeitem", { name: "Explorer" }).click();

  await page.setViewportSize({ width: 960, height: 800 });
  await expect(tree).toHaveCount(0);
  await expect(view.getByRole("button", { name: "All settings" })).toBeVisible();
  await expect(view.locator("h1")).toContainText("Explorer");

  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(tree).toBeVisible();
  await expect(view.locator("h1")).toContainText("Explorer");
  expect(errors()).toEqual([]);
});

// A wide view looks as before, also where its content is as narrow as in a narrow one (#2454).
test("a wide settings view keeps the swatches and the tables in their rows", async ({ page }) => {
  const errors = await openDemo(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await ready(page);
  await button(page, "Settings").click();
  const view = page.locator("app-settings-view");
  const width = () => view.evaluate((el) => el.clientWidth);
  // Just above the width where the view turns narrow.
  await page.setViewportSize({ width: 1280 - ((await width()) - 645), height: 800 });
  await expect.poll(width).toBe(645);

  await view.getByRole("treeitem", { name: "Appearance", exact: true }).click();
  const options = view.getByRole("option");
  await expect(options.first()).toBeVisible();
  const wrapped = await options.evaluateAll((all) =>
    all
      .filter((option) => {
        const label = option.querySelector(".label")!.getBoundingClientRect();
        const swatches = option.querySelector(".swatches")!.getBoundingClientRect();
        return swatches.top >= label.bottom;
      })
      .map((option) => option.textContent!.trim()),
  );
  expect(wrapped).toEqual([]);

  await view.getByRole("treeitem", { name: "Agents", exact: true }).click();
  const cell = view.locator("table.models tbody td").first();
  await expect(cell).toHaveCSS("display", "table-cell");
  expect(errors()).toEqual([]);
});

/** More issues and pull requests than a low window shows. */
async function longGithubLists(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const numbers = Array.from({ length: 30 }, (_, i) => i + 1);
    const repo = {
      root: "/home/demo/code/poimen",
      repo: "acme/poimen",
      status: "ok",
    };
    const item = (number: number) => ({
      number,
      title: `Item ${number}`,
      url: `https://github.com/acme/poimen/issues/${number}`,
      createdAt: "2026-07-01T10:00:00Z",
    });
    const issue = (number: number) => ({
      ...item(number),
      state: "OPEN",
      author: "demo",
      labels: [],
      assignees: [],
      milestone: null,
      parent: null,
      prs: [],
    });
    const pull = (number: number) => ({
      ...item(number),
      author: "demo",
      isDraft: false,
      additions: 1,
      deletions: 1,
      headRef: `b${number}`,
      baseRef: "main",
      isCrossRepository: false,
      reviewDecision: "REVIEW_REQUIRED",
      reviewRequests: ["demo"],
      checks: { state: "passing", passed: 1, failed: 0, pending: 0 },
    });
    const detail = {
      ...issue(30),
      body: "A long line of the body.\n\n".repeat(40),
      stateReason: null,
      subIssues: [],
      pullRequests: [],
      viewerCanUpdate: false,
      assignableUsers: [],
    };
    window.__demoOverrides = {
      github_issues: [{ ...repo, issues: numbers.map(issue), truncated: false }],
      github_pulls: {
        viewer: "demo",
        repos: [{ ...repo, pulls: numbers.map(pull) }],
      },
      github_issue_detail: detail,
      // The demo's own answer lacks fields the pane reads.
      github_pull_detail: {
        ...pull(30),
        body: detail.body,
        state: "OPEN",
        mergeable: "MERGEABLE",
        mergeStateStatus: "CLEAN",
        autoMergeAllowed: false,
        autoMerge: null,
        checks: [],
        reviews: [],
        linkedIssues: [],
        viewerCanUpdate: false,
        viewerDidAuthor: false,
        viewerCanMergeAsAdmin: false,
        headSha: "abc",
        mergeMethods: [],
        mergeBlock: null,
        reviewers: [],
        labels: [],
        assignees: [],
        assignableUsers: [],
      },
    };
  });
}

// The narrowest the app gets, with the sidebar at 340 px (#2455).
test.describe("GitHub view in the smallest window", () => {
  test.use({ viewport: { width: 720, height: 480 } });

  test("no page scrolls sideways and the scope is a select", async ({ page }) => {
    await longGithubLists(page);
    const errors = await openDemo(page);
    await ready(page);
    await button(page, "GitHub").click();
    const view = page.locator("app-github-view");
    for (const id of ["inbox", "pulls", "issues", "milestones"]) {
      await view.locator(`[data-page="${id}"]`).click();
      await expect(view.locator(`[data-page="${id}"]`)).toHaveAttribute("aria-current", "page");
      await expect(view.locator("app-loading-rows")).toHaveCount(0);
      expect(
        await view.locator(".scroll").evaluate((el) => el.scrollWidth - el.clientWidth),
        id,
      ).toBe(0);
    }
    await view.locator('[data-page="pulls"]').click();
    await expect(view.getByRole("combobox", { name: "Scope" })).toBeVisible();
    await expect(view.getByRole("button", { name: "Review requested" })).toHaveCount(0);

    await page.setViewportSize({ width: 1280, height: 800 });
    await expect(view.getByRole("button", { name: "Review requested" })).toBeVisible();
    await expect(view.getByRole("combobox", { name: "Scope" })).toHaveCount(0);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  for (const { id, row, pane } of [
    { id: "pulls", row: "tr.row", pane: "pull-detail" },
    { id: "issues", row: "app-github-issues .row", pane: "issue-detail" },
  ]) {
    test(`the ${pane} pane opens where the list is scrolled to`, async ({ page }) => {
      await longGithubLists(page);
      const errors = await openDemo(page);
      await ready(page);
      await button(page, "GitHub").click();
      const view = page.locator("app-github-view");
      await view.locator(`[data-page="${id}"]`).click();
      const scroll = view.locator(".scroll");
      const detail = view.getByTestId(pane);
      const last = view.locator(row).last();
      const top = () => scroll.evaluate((el) => el.scrollTop);

      /** The whole pane is in the visible part of the view, and its content scrolls to the end. */
      const fits = async (at: string) => {
        await expect(detail, at).toBeInViewport({ ratio: 1 });
        const outer = (await scroll.boundingBox())!;
        const box = (await detail.boundingBox())!;
        expect(box.y, at).toBeGreaterThanOrEqual(outer.y);
        expect(box.y + box.height, at).toBeLessThanOrEqual(outer.y + outer.height);
        expect(box.height, at).toBeGreaterThan(200);
        const before = await top();
        await detail.evaluate((el) => (el.scrollTop = el.scrollHeight));
        expect(
          await detail.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight),
          at,
        ).toBeLessThan(1);
        expect(await top(), at).toBe(before);
      };

      await last.scrollIntoViewIfNeeded();
      const scrolled = await top();
      expect(scrolled).toBeGreaterThan(0);
      const listed = (await last.boundingBox())!;
      // Near its left end, which the pane does not cover.
      await last.click({ position: { x: 40, y: 8 } });
      await fits("after scrolling");
      expect(await top()).toBe(scrolled);
      expect(await last.boundingBox()).toEqual(listed);

      await detail.getByRole("button", { name: "Close detail" }).click();
      await expect(detail).toHaveCount(0);
      expect(await top()).toBe(scrolled);
      expect(await last.boundingBox()).toEqual(listed);

      await scroll.evaluate((el) => (el.scrollTop = 0));
      await view
        .locator(row)
        .first()
        .click({ position: { x: 40, y: 8 } });
      await fits("at the top of the list");
      await expectNoFailures(page);
      expect(errors()).toEqual([]);
    });
  }
});

for (const size of SIZES) {
  test.describe(`layout invariants at ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    for (const view of VIEWS) {
      test(view.name, { tag: "@theme" }, async ({ page }) => {
        const errors = await openDemo(page, view.state);
        await ready(page);
        await view.open(page);
        expect(await problems(page, view), "without a color scheme").toEqual([]);
        await applyScheme(page);
        expect(await problems(page, view), "with a color scheme").toEqual([]);
        await expectNoFailures(page);
        expect(errors()).toEqual([]);
      });
    }

    test("status bar popover", async ({ page }) => {
      // The demo has no answer for the update check: an update is there to open the popover.
      await page.addInitScript(() => {
        window.__demoOverrides = {
          update_check: {
            version: "9.9.9",
            currentVersion: "0.31.0",
            notes: "Release notes",
            date: null,
          },
        };
      });
      const errors = await openDemo(page);
      await ready(page);
      await button(page, "Check for updates").click();
      await button(page, "Update available").click();
      const popover = page.locator(".update-details");
      await expect(popover.getByRole("button", { name: "Install and restart" })).toBeVisible();

      const box = (await popover.boundingBox())!;
      const bar = (await page.locator("hx-status-bar").boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.y).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(size.width);
      expect(box.y + box.height).toBeLessThanOrEqual(bar.y + 1);
      // Nothing clips or covers it: the element at its center is the popover or inside it.
      expect(
        await popover.evaluate((el) => {
          const { x, y, width, height } = el.getBoundingClientRect();
          return el.contains(document.elementFromPoint(x + width / 2, y + height / 2));
        }),
      ).toBe(true);
      await expectNoFailures(page);
      expect(errors()).toEqual([]);
    });
  });
}

test("a step of the review guide is a column of rows and text", async ({ page }) => {
  const errors = await openDemo(page);
  await ready(page);
  await openPane(page, "claude");
  await terminalShows(page, "t1", "t2");
  await button(page, "Settings").focus();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.locator("app-command-palette").getByRole("combobox").fill("Show Changes");
  await page.keyboard.press("Enter");
  const view = page.locator("app-changes-view");
  await view.getByRole("button", { name: "Guide", exact: true }).click();

  const panel = view.locator("app-guide-panel");
  const title = (await panel
    .getByRole("button", { name: "1. The serve configuration" })
    .boundingBox())!;
  const text = (await panel.getByText("Start here:").boundingBox())!;
  const ref = (await panel.getByRole("button", { name: "angular.json:4" }).boundingBox())!;
  expect(text.y).toBeGreaterThanOrEqual(title.y + title.height);
  expect(ref.y).toBeGreaterThanOrEqual(text.y + text.height);
  expect(title.width).toBeGreaterThan(200);
  expect(ref.width).toBeGreaterThan(200);
  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});
