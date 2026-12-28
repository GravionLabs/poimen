// The first start (#1443, ADR 0022) on the fake variant: no saved UI state, so setup opens by itself.
import { expect, test, type Page } from "@playwright/test";
import { expectAccessible } from "./a11y";
import { EMPTY_SNAPSHOT, startup } from "./fake-base";
import { calls, expectNoFailures, openFake } from "./support";

const ANSWERS = {
  ...startup(EMPTY_SNAPSHOT),
  local_check: {
    version: "0.0.0",
    protocol: 1,
    checks: [
      { id: "git", status: "ok" },
      { id: "gh", status: "ok" },
      { id: "gh_auth", status: "missing", detail: "not logged in", fix: "gh auth login" },
      { id: "claude", status: "ok" },
    ],
  },
  setup_agents: { agents: ["claude"], seeded: false, layouts: {} },
  get_harnesses: [{ id: "claude", command: ["claude"], available: true }],
  hooks_status: [{ agent: "claude", state: "missing", mcp: "missing" }],
};

const setupDialog = (page: Page) => page.getByRole("dialog", { name: "Set up poimen" });

const saved = (page: Page) =>
  page.evaluate(() => JSON.parse(localStorage.getItem("poimen.ui-state") ?? "{}").onboarding);

test.describe("first start", () => {
  test(
    "setup walks through its steps, writes nothing and finishes on the start page",
    { tag: "@theme" },
    async ({ page }) => {
      const errors = await openFake(page, ANSWERS, { sidebarWidth: 340 });
      const dialog = setupDialog(page);
      await expect(dialog).toBeVisible();
      await expect(dialog.getByText("gh auth login")).toBeVisible();
      // The hooks dialog stays away: the integrations step makes the offer.
      await expect(page.getByRole("dialog")).toHaveCount(1);
      await expectAccessible(page, "first-run-setup");

      const next = dialog.getByRole("button", { name: "Next", exact: true });
      await next.click();
      await expect(dialog.getByRole("button", { name: "Claude Code" })).toBeVisible();
      await next.click();
      await expect(dialog.getByRole("button", { name: "System" })).toBeVisible();
      await next.click();
      await expect(dialog.getByRole("button", { name: /Install hooks and MCP/ })).toBeVisible();
      await next.click();
      await expect(dialog.getByRole("switch", { name: "Sound when done" })).toBeVisible();
      await expect(dialog.getByRole("switch", { name: "System notifications" })).toBeVisible();
      await next.click();
      expect(await saved(page)).toEqual({ lastStep: "space" });
      await dialog.getByRole("button", { name: "Finish", exact: true }).click();

      await expect(dialog).toBeHidden();
      await expect(page.getByRole("heading", { name: "No spaces yet" })).toBeVisible();
      expect(await saved(page)).toMatchObject({ outcome: "completed" });
      const written = (await calls(page)).filter((c) =>
        /^(set_(?!terminal)|hooks_install)/.test(c.command),
      );
      expect(written).toEqual([]);
      await expectNoFailures(page);
      expect(errors()).toEqual([]);
    },
  );

  test("Escape asks before skipping, and a closed setup stays closed", async ({ page }) => {
    const errors = await openFake(page, ANSWERS, { sidebarWidth: 340 });
    const dialog = setupDialog(page);
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog.getByText("Skip setup?")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog.getByText("Skip setup?")).toBeHidden();
    await page.keyboard.press("Escape");
    await dialog.getByRole("button", { name: "Skip setup" }).click();
    await expect(dialog).toBeHidden();
    expect(await saved(page)).toMatchObject({ lastStep: "tools", outcome: "dismissed" });

    await page.reload();
    await expect(page.getByRole("heading", { name: "No spaces yet" })).toBeVisible();
    await expect(dialog).toBeHidden();
    expect(errors()).toEqual([]);
  });
});
