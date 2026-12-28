// Smoke tests on the demo variant (#1156): whole views open with no unanswered command and no error.
import { expect, test } from "@playwright/test";
import { expectAccessible } from "./a11y";
import { button, expectNoFailures, openDemo, openPane, ready } from "./support";

test.describe("demo backend", () => {
  test("the app starts and shows the sidebar", { tag: "@theme" }, async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    await expect(page.getByText("billing-api").first()).toBeVisible();
    await expectAccessible(page, "sidebar");
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("the Runs view opens", { tag: "@theme" }, async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    await button(page, "Runs").click();
    await expect(page.getByText("Writing the demo backend").first()).toBeVisible();
    await expectAccessible(page, "runs");
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("the Scripts view opens for the focused space", { tag: "@theme" }, async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    await openPane(page, "shell");
    await button(page, "Scripts").click();
    await expect(page.getByText("Reviews the changes of the branch").first()).toBeVisible();
    await expectAccessible(page, "scripts");
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("the pull request page lists the pull request of the demo", async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    await button(page, "GitHub").click();
    const view = page.locator("app-github-view");
    await view.locator('[data-page="pulls"]').click();
    await expect(view.locator("tr.row td.c-title")).toContainText(
      "feat(demo): a demo backend for the screenshots",
    );
    await expect(view.getByText("Could not read the pull requests")).toHaveCount(0);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("each issue of the demo opens with its title, state and labels", async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    await button(page, "GitHub").click();
    const view = page.locator("app-github-view");
    await view.locator('[data-page="issues"]').click();
    const issues = view.locator("app-github-issues");
    const detail = view.locator("app-issue-detail");
    const open = async (title: string, state: string, label: string) => {
      await issues.locator(".row .title", { hasText: title }).click();
      await expect(detail).toContainText(title);
      await expect(detail).toContainText(`State ${state}`);
      await expect(detail).toContainText(`Labels ${label}`);
      // The pane covers the list in this window.
      await detail.getByRole("button", { name: "Close detail" }).click();
    };

    await open("tooltip delay", "open", "pbi");
    await open("new screenshots from component fixtures", "open", "pbi");
    await open("card height jumps while an agent works", "open", "bug");
    await issues.getByRole("combobox", { name: "State" }).click();
    await page.getByRole("option", { name: "Closed" }).click();
    await open("space cards", "closed", "pbi");
    await open("tab strip in the shell", "closed", "pbi");
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("the palette button at the bottom left opens and closes the command palette", async ({
    page,
  }) => {
    const errors = await openDemo(page);
    await ready(page);
    const launcher = page.locator("app-palette-launcher").getByRole("button");
    const palette = page.getByRole("dialog", { name: "Command palette" });
    await launcher.click();
    await expect(palette).toBeVisible();
    // The backdrop of the open palette covers the button: a second click at the same spot closes it.
    const box = (await launcher.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect(palette).toBeHidden();
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("the command palette opens and closes", { tag: "@theme" }, async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    await page.keyboard.press("ControlOrMeta+Shift+P");
    await expect(page.getByText("Close Tab").first()).toBeVisible();
    await expectAccessible(page, "command-palette");
    await page.keyboard.press("Escape");
    await expect(page.getByText("Close Tab").first()).toBeHidden();
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  test("the settings open", { tag: "@theme" }, async ({ page }) => {
    const errors = await openDemo(page);
    await ready(page);
    await button(page, "Settings").click();
    await expect(page.getByText("Color scheme").first()).toBeVisible();
    await expectAccessible(page, "settings");
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });
});
