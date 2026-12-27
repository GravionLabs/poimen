// The main write flows (#2682) on the demo variant, whose backend keeps what they wrote.
import { expect, test } from "@playwright/test";
import { button, expectNoFailures, openDemo, openPane, ready, terminalShows } from "./support";

test("stage, commit and push in the Changes tab", async ({ page }) => {
  const errors = await openDemo(page);
  await ready(page);
  await openPane(page, "claude");
  await terminalShows(page, "t1", "t2");
  // Out of the terminal, which takes the keys.
  await page.getByRole("button", { name: "Settings", exact: true }).first().focus();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.locator("app-command-palette").getByRole("combobox").fill("Show Changes");
  await page.keyboard.press("Enter");
  const view = page.locator("app-changes-view");
  await view.getByText("Uncommitted").click();
  const files = view.getByRole("listbox", { name: "Changed files" });
  await expect(files.getByRole("option")).toHaveCount(3);

  // The button of a row shows while the pointer is on it.
  const row = files.getByRole("option", { name: /angular\.json/ });
  await row.hover();
  await row.getByRole("button", { name: "Stage angular.json" }).click();
  await expect(view.getByRole("button", { name: "Commit (1)" })).toBeDisabled();
  await expect(files.getByRole("group", { name: "Staged" }).getByRole("option")).toHaveCount(1);
  await files.getByRole("button", { name: "Stage all", exact: true }).click();
  await view.getByRole("textbox", { name: "Commit message" }).fill("feat: keep the writes");
  await view.getByRole("button", { name: "Commit (3)" }).click();
  await expect(view.getByRole("status").filter({ hasText: "3 files changed" })).toBeVisible();
  await expect(files.getByRole("option")).toHaveCount(0);

  await view.getByRole("button", { name: "Push", exact: true }).click();
  await expect(
    view.getByRole("status").filter({ hasText: "To github.com:acme/poimen.git" }),
  ).toBeVisible();
  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});

test("approve and merge a pull request", async ({ page }) => {
  const errors = await openDemo(page);
  await ready(page);
  await button(page, "GitHub").click();
  const view = page.locator("app-github-view");
  await view.locator('[data-page="pulls"]').click();
  await view.locator("tr.row td.c-title").click();
  const detail = view.getByRole("complementary", { name: "Pull request detail" });
  const merge = detail.getByTestId("pr-merge");
  await expect(merge).toBeDisabled();

  await detail.getByTestId("pr-approve").click();
  await expect(detail.getByTestId("detail-reviews")).toContainText("demo");
  await expect(merge).toBeEnabled();
  await merge.click();
  await detail.getByTestId("merge-submit").click();

  // The list holds open pull requests only; the chip of the space says what became of it.
  await expect(view.locator("tr.row")).toHaveCount(0);
  // The app reads the branches' pull requests again when the window gets the focus.
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(
    page.getByRole("button", { name: /Open pull request.*#1112, merged/ }).first(),
  ).toBeVisible();
  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});

test("edit an issue and see the saved text", async ({ page }) => {
  const errors = await openDemo(page);
  await ready(page);
  await button(page, "GitHub").click();
  const view = page.locator("app-github-view");
  await view.locator('[data-page="issues"]').click();
  const row = view.locator("app-github-issues .row .title", { hasText: "tooltip delay" });
  await row.click();
  const detail = view.locator("app-issue-detail");
  await detail.getByTestId("body-edit").click();
  await detail.getByTestId("body-input").fill("The delay is 300 ms.");
  await detail.getByTestId("body-save").click();
  await expect(detail.getByTestId("body-form")).toHaveCount(0);
  await expect(detail.getByTestId("detail-body")).toHaveText("The delay is 300 ms.");

  // Read again from the backend, not from what the pane kept.
  await detail.getByRole("button", { name: "Close detail" }).click();
  await row.click();
  await expect(detail.getByTestId("detail-body")).toHaveText("The delay is 300 ms.");
  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});
