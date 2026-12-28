// Editing in the file preview tab (#1337) on the fake backend: edit, dirty mark, save with the
// keyboard, and the question before a dirty tab closes.
import { expect, test } from "@playwright/test";
import { startup } from "./fake-base";
import { calls, expectNoFailures, openFake } from "./support";

const PATH = "/work/alpha/notes.txt";
const TAB = `preview:${PATH}`;

const answers = () => ({
  ...startup(),
  preview_watch: null,
  preview_unwatch: null,
  set_unsaved: null,
  preview_read: { state: "text", text: "first line\n", size: 11, hash: "h1" },
  preview_write: { state: "saved", hash: "h2" },
});

const state = {
  sidebarWidth: 340,
  defaultsSeeded: true,
  editor: {
    groups: [{ id: 1, tabs: [{ paneId: TAB, pinned: true }], activeId: TAB }],
    layout: { kind: "group", id: 1 },
    focusedId: 1,
  },
};

test("edits a file, marks it unsaved, saves it and asks before closing", async ({ page }) => {
  const errors = await openFake(page, answers(), state);
  const preview = page.locator("app-file-preview");
  const source = preview.locator(".cm-content");
  const mark = page.getByRole("img", { name: "Unsaved changes" });
  const save = preview.getByRole("button", { name: "Save", exact: true });
  await expect(source).toHaveText("first line");

  await preview.getByRole("button", { name: "Edit", exact: true }).click();
  await expect(source).toBeFocused();
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.type("second line");
  await expect(mark).toBeVisible();
  await expect(save).toBeEnabled();

  await page.keyboard.press("ControlOrMeta+s");
  await expect(mark).toBeHidden();
  const writes = (await calls(page)).filter((c) => c.command === "preview_write");
  expect(writes.map((c) => c.args)).toEqual([
    { path: PATH, text: "first line\nsecond line", expectedHash: "h1" },
  ]);

  // Undo reaches back over the save.
  await page.keyboard.press("ControlOrMeta+z");
  await expect(source).toHaveText("first line");
  await expect(mark).toBeVisible();

  await page.getByRole("tab", { name: "notes.txt" }).locator(".close").click();
  const dialog = page.getByRole("alertdialog", { name: "Save changes?" });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(preview).toBeVisible();
  await page.getByRole("tab", { name: "notes.txt" }).locator(".close").click();
  await dialog.getByRole("button", { name: "Discard" }).click();
  await expect(preview).toBeHidden();

  expect(errors()).toEqual([]);
  await expectNoFailures(page);
});
