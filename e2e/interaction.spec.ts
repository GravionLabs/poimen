// Interaction tests on the fake variant (#1156): the backend answers what the test set up and logs every call,
// so a test asserts what an action called. Focus and keys are those of `ui/dialog-shell/dialog-contract.ts`.
import { expect, test } from "@playwright/test";
import { expectAccessible } from "./a11y";
import { EMPTY_SNAPSHOT, SNAPSHOT, SPACE, startup } from "./fake-base";
import { calls, clearCalls, expectNoFailures, openFake, openPane } from "./support";

test.describe("fake backend", () => {
  test(
    "the shortcuts dialog takes the focus and gives it back on Escape",
    { tag: "@theme" },
    async ({ page }) => {
      const errors = await openFake(page, startup());
      await expect(page.getByText("alpha").first()).toBeVisible();
      const opener = page.getByRole("button", { name: "Settings", exact: true }).first();
      await opener.focus();
      await expect(opener).toBeFocused();

      await page.keyboard.press("ControlOrMeta+/");
      const dialog = page.getByRole("dialog", { name: "Keyboard shortcuts" });
      await expect(dialog).toBeVisible();
      await expect(dialog.locator(":focus")).toHaveCount(1);
      await expectAccessible(page, "shortcuts-dialog");

      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(opener).toBeFocused();
      await expectNoFailures(page);
      expect(errors()).toEqual([]);
    },
  );

  test("closing a tab releases its terminal with close_terminal", async ({ page }) => {
    const nextId = 7;
    const errors = await openFake(page, {
      ...startup(),
      open_terminal: { id: nextId },
      terminal_resize: null,
      terminal_input: null,
      tab_focus: null,
      close_terminal: null,
      set_terminal_colors: null,
    });
    await openPane(page, "shell");
    await expect
      .poll(async () => (await calls(page)).map((c) => c.command))
      .toContain("open_terminal");
    await clearCalls(page);

    await page.getByRole("tab", { name: /shell/ }).locator(".close").click();
    await expect
      .poll(async () => (await calls(page)).filter((c) => c.command === "close_terminal"))
      .toEqual([{ command: "close_terminal", args: { id: nextId } }]);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("the scrolled sidebar stays put until a re-sort moves the active row", async ({ page }) => {
    const ids = Array.from({ length: 30 }, (_, i) => `s${i + 1}`);
    const snapshot = (firstLabel: string) => ({
      spaces: ids.map((id, i) => ({
        ...SPACE,
        space_id: id,
        number: i + 1,
        label: i === 0 ? firstLabel : `space-${String(i).padStart(2, "0")}`,
      })),
      // A terminal in every space: the app rebuilds a space without one.
      tabs: ids.map((id, i) => ({
        ...SNAPSHOT.tabs[0],
        tab_id: `tab${i + 1}`,
        space_id: id,
        root: { kind: "terminal", terminal_id: `t${i + 1}` },
        active_terminal: `t${i + 1}`,
      })),
      terminals: ids.map((id, i) => ({
        ...SNAPSHOT.terminals[0],
        terminal_id: `t${i + 1}`,
        tab_id: `tab${i + 1}`,
        space_id: id,
        focused: i === 0,
        label: i === 0 ? "shell" : `term-${i}`,
      })),
    });
    const errors = await openFake(page, {
      ...startup(snapshot("aaa")),
      get_settings: { sidebarSort: "name" },
      open_terminal: { id: 7 },
      terminal_resize: null,
      terminal_input: null,
      tab_focus: null,
      set_terminal_colors: null,
    });
    await openPane(page, "shell");
    const sidebar = page.locator("app-sidebar");
    const active = sidebar.locator(".row.active");
    await expect(active).toBeInViewport();
    const last = sidebar.getByText("space-29", { exact: true });
    await last.scrollIntoViewIfNeeded();
    await expect(active).not.toBeInViewport();

    /** Pushes `next` as a backend change and waits until the app read and rendered it. */
    const push = async (next: unknown) => {
      await clearCalls(page);
      await page.evaluate((next) => {
        window.__demo!.set("snapshot", next);
        window.__demo!.emit("backend", { kind: "terminal.created" });
      }, next);
      await expect
        .poll(async () => (await calls(page)).map((c) => c.command))
        .toContain("snapshot");
      await page.evaluate(
        () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
      );
    };

    await push(snapshot("aaa"));
    await expect(last).toBeInViewport();
    await expect(active).not.toBeInViewport();

    // Renamed, the active space sorts into the middle of the list.
    await push(snapshot("space-15a"));
    await expect(active).toBeInViewport();
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test(
    "without spaces the start page leads to the space dialog and the palette",
    { tag: "@theme" },
    async ({ page }) => {
      const errors = await openFake(page, {
        ...startup(EMPTY_SNAPSHOT),
        list_dirs: [],
        resolve_space_template: null,
      });
      await expect(page.getByRole("heading", { name: "No spaces yet" })).toBeVisible();
      await expect(page.locator("app-sidebar").getByText("No spaces yet")).toBeVisible();
      await expect(page.getByText("No matching spaces")).toHaveCount(0);
      await expectAccessible(page, "start-page");

      const opener = page.getByRole("button", { name: "New space…" });
      await opener.click();
      const dialog = page.getByRole("dialog", { name: /space/i });
      await expect(dialog).toBeVisible();
      await expectAccessible(page, "space-dialog");
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(opener).toBeFocused();

      // The start page's own button; the palette button of the shell has the same name.
      const startPage = page.locator("app-start-page");
      await startPage.getByRole("button", { name: /^Command palette/ }).click();
      await expect(page.locator("app-command-palette").getByRole("combobox")).toBeVisible();
      await expectNoFailures(page);
      expect(errors()).toEqual([]);
    },
  );
});
