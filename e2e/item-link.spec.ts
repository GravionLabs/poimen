// "Open Item from Link…" (#2468): the palette entry, the field, what the link names, and "Open".
import { expect, test } from "@playwright/test";
import { expectAccessible } from "./a11y";
import { calls, expectNoFailures, openDemo, ready } from "./support";

const STARTS = ["pr_worktree", "task_worktree", "create_space", "terminal_create", "agent_start"];

test(
  "an item from a link is shown first and opened by the click",
  { tag: "@theme" },
  async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    const started = async () =>
      (await calls(page)).map((c) => c.command).filter((c) => STARTS.includes(c));

    await page.keyboard.press("ControlOrMeta+Shift+P");
    await page.locator("app-command-palette").getByRole("combobox").fill("Open Item from Link");
    await page.keyboard.press("Enter");
    const link = page.getByRole("textbox", { name: "Link" });
    await expect(link).toBeFocused();
    await link.fill("poimen://task?repo=acme/poimen&issue=1109&pr=1112");
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Open this item?" });
    await expect(dialog).toContainText("#1109 A demo backend for the screenshots (open)");
    await expect(dialog).toContainText("feat/1109-demo-backend");
    await expect(dialog.getByRole("region", { name: /written by partition-bot/ })).toContainText(
      "two fix rounds did not turn the e2e check green",
    );
    await expect(dialog.getByRole("button", { name: "Cancel" })).toBeFocused();
    await expectAccessible(page, "item-dialog");
    expect(await started()).toEqual([]);

    await dialog.getByRole("button", { name: "Open", exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect.poll(started).toEqual(["pr_worktree", "create_space"]);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  },
);
