// The header of the Changes tab: its controls line up (#2042), label and branch keep a gap (#2043).
import { expect, test, type Locator, type Page } from "@playwright/test";
import { startup } from "./fake-base";
import { expectNoFailures, openFake, openPane } from "./support";

const answers = () => ({
  ...startup(),
  open_terminal: { id: 1 },
  terminal_resize: null,
  terminal_input: null,
  tab_focus: null,
  close_terminal: null,
  changes_list: {
    base: "origin/release/next",
    scope: "base",
    from: "abc",
    files: [],
  },
  changes_findings: null,
  changes_guide: null,
  changes_pr_state: { branch: "feat/x", base: "release/next", pushed: false, existing: null },
});

async function openChanges(page: Page): Promise<Locator> {
  await openPane(page, "shell");
  // Out of the terminal, which takes the keys.
  await page.getByRole("button", { name: "Settings", exact: true }).first().focus();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.locator("app-command-palette").getByRole("combobox").fill("Show Changes");
  await page.keyboard.press("Enter");
  const header = page.locator("app-changes-view header").first();
  await expect(header).toBeVisible();
  return header;
}

const height = async (locator: Locator): Promise<number> => (await locator.boundingBox())!.height;

test("the select buttons of the Changes header are as high as its buttons", async ({ page }) => {
  await openFake(page, answers());
  const header = await openChanges(page);

  const button = await height(header.getByRole("button", { name: "All files" }));
  const scope = await height(
    header.locator("hx-select-button.scope .hx-select-button-option").first(),
  );
  const layout = await height(
    header.locator("hx-select-button.layout .hx-select-button-option").first(),
  );
  expect(Math.abs(scope - button)).toBeLessThanOrEqual(1);
  expect(Math.abs(layout - button)).toBeLessThanOrEqual(1);
  await expectNoFailures(page);
});

test("a commit message survives a switch to another tab", async ({ page }) => {
  await openFake(page, answers());
  const header = await openChanges(page);
  await header.getByText("Uncommitted").click();
  const message = page.getByRole("textbox", { name: "Commit message" });
  await message.fill("fix: keep me");

  await page.getByRole("tab", { name: /shell/ }).first().click();
  await expect(message).toBeHidden();
  await page.getByRole("tab", { name: /Changes/ }).click();

  await expect(message).toHaveValue("fix: keep me");
  await expectNoFailures(page);
});

test("the Changes header keeps a gap between Base and the branch", async ({ page }) => {
  await openFake(page, answers());
  const header = await openChanges(page);

  const label = (await header.locator(".base .label").boundingBox())!;
  const ref = (await header.locator(".base .ref").boundingBox())!;
  expect(ref.x - (label.x + label.width)).toBeGreaterThanOrEqual(2);
  await expectNoFailures(page);
});
