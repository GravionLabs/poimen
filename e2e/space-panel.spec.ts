// The space panel (#1424, #1632) on the fake backend: toggle, one view at a time, empty state, active space, width, restart.
import { expect, test } from "@playwright/test";
import { expectAccessible } from "./a11y";
import { startup } from "./fake-base";
import { calls, expectNoFailures, openFake, openPane } from "./support";

const answers = () => ({
  ...startup(),
  open_terminal: { id: 1 },
  terminal_resize: null,
  terminal_input: null,
  tab_focus: null,
  close_terminal: null,
  set_terminal_colors: null,
  // The Files section.
  fs_list: [{ name: "README.md", kind: "file", ignored: false }],
  fs_watch: null,
  fs_unwatch: null,
  repo_prefix: "",
  changes_list: { base: "main", scope: "base", from: "abc", files: [] },
});

test.describe("space panel", () => {
  test(
    "toggles by button, shortcut and palette and keeps its state",
    { tag: "@theme" },
    async ({ page }) => {
      const errors = await openFake(page, answers());
      await expect(page.getByText("alpha").first()).toBeVisible();
      const panel = page.getByRole("complementary", { name: "Project" });
      const button = page.getByRole("button", { name: /^Files/ });
      // The rail item is marked only while the panel is open, whoever toggles it (#1562).
      await expect(panel).toBeHidden();
      await expect(button).toHaveAttribute("aria-pressed", "false");

      await button.click();
      await expect(panel).toBeVisible();
      await expect(button).toHaveAttribute("aria-pressed", "true");
      await expect(panel.getByText("No space is active")).toBeVisible();

      await button.click();
      await expect(panel).toBeHidden();
      await expect(button).toHaveAttribute("aria-pressed", "false");

      await button.focus();
      await page.keyboard.press("Enter");
      await expect(panel).toBeVisible();
      await expect(button).toHaveAttribute("aria-pressed", "true");
      await page.keyboard.press("Space");
      await expect(panel).toBeHidden();

      await page.keyboard.press("ControlOrMeta+l");
      await expect(panel).toBeVisible();
      await expect(button).toHaveAttribute("aria-pressed", "true");
      await page.keyboard.press("ControlOrMeta+l");
      await expect(panel).toBeHidden();
      await expect(button).toHaveAttribute("aria-pressed", "false");

      await page.keyboard.press("ControlOrMeta+Shift+P");
      await page.locator("app-command-palette").getByRole("combobox").fill("Toggle Project Panel");
      await page.keyboard.press("Enter");
      await expect(panel).toBeVisible();

      await openPane(page, "shell");
      await expect(panel.getByRole("heading", { name: "alpha" })).toBeVisible();
      await expectAccessible(page, "space-panel");

      const handle = panel.getByRole("separator", { name: "Resize project panel" });
      await handle.focus();
      await handle.press("End");
      const width = async (selector: string) => (await page.locator(selector).boundingBox())!.width;
      // The editor area keeps its minimum, and the panel stands right of it.
      expect(Math.round(await width(".hx-app-shell-main"))).toBe(320);
      await handle.press("Home");
      expect(Math.round(await width("app-space-panel"))).toBe(220);
      await handle.press("ArrowLeft");

      // A narrower window shrinks the panel instead of the editor area.
      await handle.press("End");
      await page.setViewportSize({ width: 900, height: 800 });
      expect(await width(".hx-app-shell-main")).toBeGreaterThanOrEqual(320);
      await page.setViewportSize({ width: 1280, height: 800 });
      await handle.press("Home");
      await handle.press("ArrowLeft");

      await page.reload();
      await expect(panel).toBeVisible();
      expect(Math.round(await width("app-space-panel"))).toBe(230);
      await expectNoFailures(page);
      expect(errors()).toEqual([]);
    },
  );

  test("shows the changed files and the checks of the space", async ({ page }) => {
    const changed = (path: string, status: string) => ({
      path,
      old_path: null,
      status,
      additions: 3,
      deletions: 1,
      binary: false,
      staged: false,
      conflicted: false,
    });
    const errors = await openFake(page, {
      ...answers(),
      repo_info: { "/work/alpha": { branch: "feat/panel", worktree: false } },
      repo_root: "/work/alpha",
      branch_pulls: {
        "/work/alpha": {
          number: 12,
          title: "Add the space panel",
          url: "https://github.com/o/r/pull/12",
          state: "open",
          isDraft: false,
          checks: { state: "failing", passed: 1, failed: 1, pending: 0 },
          headSha: "abc",
        },
      },
      github_pull_detail: {
        checks: [
          { name: "build", state: "passing", url: null },
          { name: "test", state: "failing", url: "https://github.com/o/r/actions/runs/1" },
        ],
      },
      changes_list: {
        base: "origin/release/next",
        scope: "base",
        from: "abc",
        files: [changed("src/panel.ts", "modified"), changed("docs/panel.md", "added")],
      },
      changes_file: { state: "text", old: "one", new: "two" },
      preview_read: { state: "text", text: "two", size: 3, hash: "h1" },
      changes_findings: { state: "none" },
      changes_guide: null,
      changes_pr_state: { pushed: false, pull: null, base: "release/next", branch: "feat/panel" },
    });
    await openPane(page, "shell");
    const rail = (name: string) => page.getByRole("button", { name: new RegExp(`^${name}`) });
    const panel = page.getByRole("complementary", { name: "Project" });
    // One view at a time (#1632): a click on an item shows that view, on the shown one collapses.
    await rail("Files").click();
    await expect(panel.getByRole("tree", { name: "Files" })).toContainText("README.md");
    await expect(panel.getByRole("button", { name: "#12" })).toBeHidden();
    await expect(rail("Files")).toHaveAttribute("aria-pressed", "true");
    await expect(rail("Changes")).toHaveAttribute("aria-pressed", "false");

    await rail("Checks").click();
    await expect(panel.getByRole("button", { name: "#12" })).toBeVisible();
    await expect(panel.getByRole("button", { name: "Open the log of test" })).toBeVisible();
    // The app reads the watches by itself at the start of the server session (app.config.ts).
    await expect
      .poll(async () => (await calls(page)).some((c) => c.command === "pr_watch_list"))
      .toBe(true);
    const watch = panel.getByRole("switch", { name: "Watch pull request" });
    await expect(watch).not.toBeChecked();
    await watch.click();
    await expect
      .poll(async () => (await calls(page)).find((c) => c.command === "pr_watch_set")?.args)
      .toMatchObject({ number: 12 });
    await expect(panel.getByRole("tree", { name: "Files" })).toBeHidden();
    await expect(rail("Checks")).toHaveAttribute("aria-pressed", "true");
    await rail("Checks").click();
    await expect(panel).toBeHidden();

    await page.keyboard.press("ControlOrMeta+Shift+P");
    await page.locator("app-command-palette").getByRole("combobox").fill("Toggle Project Changes");
    await page.keyboard.press("Enter");
    await expect(rail("Changes")).toHaveAttribute("aria-pressed", "true");
    const file = panel.getByRole("button", { name: /panel\.ts/ });
    await file.click({ button: "right" });
    await expect(page.getByRole("menuitem", { name: "Open in external editor" })).toBeVisible();
    await page.keyboard.press("Escape");
    await page.screenshot({ path: `tmp/e2e/space-panel-${test.info().project.name}.png` });
    await file.click();
    await expect(page.locator("app-changes-view .file.selected")).toHaveAttribute(
      "data-path",
      "src/panel.ts",
    );
    await expect(panel.getByRole("heading", { name: "alpha: Changes" })).toBeVisible();
    expect(errors()).toEqual([]);
  });
});
