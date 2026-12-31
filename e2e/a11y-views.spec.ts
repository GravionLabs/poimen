// The accessibility scan of the main views (#2680): each one is opened on the demo backend with what
// a user does, waits for its content and is scanned in both themes.
import { expect, test, type Page } from "@playwright/test";
import { expectAccessible, type Screen } from "./a11y";
import { button, expectNoFailures, openDemo, openPane, ready, terminalShows } from "./support";

/** Runs the command `title` of the command palette. */
async function command(page: Page, title: string): Promise<void> {
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.locator("app-command-palette").getByRole("combobox").fill(title);
  await page.getByText(title, { exact: true }).first().click();
}

/** Opens the pane of the agent `claude` and waits until its terminals have drawn. */
async function openClaude(page: Page): Promise<void> {
  await openPane(page, "claude");
  await terminalShows(page, "t1", "t2");
}

/** Picks `item` in the context menu of the editor tab of the agent. */
async function fromTabMenu(page: Page, item: string): Promise<void> {
  await openClaude(page);
  await page
    .getByRole("tab", { name: /claude/ })
    .first()
    .click({ button: "right" });
  await page.getByRole("menuitem", { name: item }).click();
}

interface View {
  screen: Screen;
  /** Saved UI state on top of the one every test starts from. */
  state?: object;
  /** Opens the view and waits for its content. */
  open: (page: Page) => Promise<void>;
}

const VIEWS: View[] = [
  {
    screen: "github-pulls",
    open: async (page) => {
      await button(page, "GitHub").click();
      const view = page.locator("app-github-view");
      await view.locator('[data-page="pulls"]').click();
      await expect(view.locator("tr.row td.c-title")).toContainText(
        "feat(demo): a demo backend for the screenshots",
      );
    },
  },
  {
    screen: "github-issues",
    open: async (page) => {
      await button(page, "GitHub").click();
      const view = page.locator("app-github-view");
      await view.locator('[data-page="issues"]').click();
      await expect(view.getByText("tooltip delay").first()).toBeVisible();
    },
  },
  {
    screen: "changes",
    open: async (page) => {
      await openClaude(page);
      await command(page, "Show Changes");
      await expect(
        page.locator("app-changes-view .cm-content").getByText("configurations").first(),
      ).toBeVisible();
      // The language of the diff loads lazily, and its colors count for the contrast rule.
      await expect(
        page.locator('app-changes-view .cm-content ins > span[class^="ͼ"]').first(),
      ).toBeVisible();
    },
  },
  {
    screen: "chat",
    open: async (page) => {
      await fromTabMenu(page, "Open as chat");
      await expect(page.getByRole("region", { name: "Conversation" })).toContainText(
        "Why does the reconnect test fail on CI?",
      );
    },
  },
  {
    screen: "flow",
    open: async (page) => {
      await fromTabMenu(page, "Open agent flow");
      await expect(page.locator("app-flow-view")).toContainText(
        "#1109 docs(site): new screenshots from component fixtures",
      );
    },
  },
  {
    screen: "agent-board",
    open: async (page) => {
      await command(page, "Open Agents");
      await expect(page.getByRole("group", { name: "Bash: cargo test -p billing" })).toBeVisible();
    },
  },
  {
    screen: "space-board",
    open: async (page) => {
      await command(page, "Open Space Board");
      await expect(page.getByRole("heading", { name: "In progress" })).toBeVisible();
      await expect(page.getByRole("group", { name: /^Space poimen, in / })).toBeVisible();
    },
  },
  {
    screen: "file-preview",
    state: { spacePanel: { open: true, width: 300 } },
    open: async (page) => {
      await openClaude(page);
      await page.locator("app-space-panel").getByText("angular.json").first().dblclick();
      await expect(page.locator("app-file-preview .cm-content")).toContainText('"port": 1422');
    },
  },
  {
    screen: "tab-menu",
    open: async (page) => {
      await openClaude(page);
      await page
        .getByRole("tab", { name: /claude/ })
        .first()
        .click({ button: "right" });
      await expect(page.getByRole("menuitem", { name: "Open as chat" })).toBeVisible();
    },
  },
  {
    screen: "space-overview",
    open: async (page) => {
      await openClaude(page);
      await command(page, "Show Space Overview");
      const overview = page.locator("app-space-overview");
      await expect(overview.getByRole("table", { name: "Panes" })).toContainText("review");
      await expect(overview.getByText("(not created yet)")).toBeVisible();
    },
  },
];

for (const { screen, state, open } of VIEWS) {
  test(`the ${screen} view is scanned`, { tag: "@theme" }, async ({ page }) => {
    const errors = await openDemo(page, state);
    await ready(page);
    await open(page);
    await expectAccessible(page, screen);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });
}
