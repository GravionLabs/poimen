// The pane editor (#1402) on the fake backend: open it by shortcut beside the pane, browse the tree,
// read a file, focus it again, and close it without touching the pane.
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
  fs_pane_root: "/work/alpha",
  // The fake answers every folder with the same listing.
  fs_list: [
    { name: "src", kind: "dir", ignored: false },
    { name: "notes.txt", kind: "file", ignored: false },
    { name: "build.log", kind: "file", ignored: true },
  ],
  fs_search: ["src/main.rs"],
  fs_watch: null,
  fs_unwatch: null,
  repo_prefix: "",
  changes_list: { base: "main", scope: "base", from: "abc", files: [] },
  preview_read: { state: "text", text: "first line\n", size: 11, hash: "h1" },
});

test(
  "opens the editor of a pane, browses its files and reads one",
  { tag: "@theme" },
  async ({ page }) => {
    const errors = await openFake(page, answers());
    await openPane(page, "shell");
    // Outside the terminal: a focused terminal keeps Ctrl chords for its program.
    await page.getByRole("button", { name: /^Files/ }).focus();
    await page.keyboard.press("ControlOrMeta+Shift+E");

    const editor = page.locator("app-pane-editor");
    await expect(editor).toBeVisible();
    await expect(page.locator("app-terminal-view")).toBeVisible();
    const tree = editor.getByRole("tree", { name: "Files" });
    await expect(tree.getByRole("treeitem")).toHaveCount(3);

    const folder = tree.locator('[data-key="src"]');
    await folder.getByText("src", { exact: true }).first().click();
    await expect(folder).toHaveAttribute("aria-expanded", "true");
    await folder.focus();
    await page.keyboard.press("ArrowLeft");
    await expect(folder).toHaveAttribute("aria-expanded", "false");

    await tree.getByText("notes.txt", { exact: true }).click();
    const source = editor.locator(".cm-content");
    await expect(source).toHaveText("first line");
    await expect(source).toHaveAttribute("contenteditable", "false");
    await expectAccessible(page, "pane-editor");
    await page.screenshot({
      path: `tmp/e2e/pane-editor-${test.info().project.name}.png`,
    });

    // Quick open, with the keys inside the editor.
    await source.click();
    await page.keyboard.press("ControlOrMeta+P");
    const finder = editor.getByRole("dialog", { name: "Quick open" });
    await expect(finder.getByRole("combobox")).toBeFocused();
    await expect(finder.getByRole("option")).toHaveText(["src/main.rs"]);
    await page.keyboard.press("Escape");
    await expect(finder).toBeHidden();
    await page.keyboard.press("ControlOrMeta+P");
    await finder.getByRole("combobox").fill("main");
    await expect(finder.locator("mark")).toHaveText("main");
    await page.screenshot({
      path: `tmp/e2e/quick-open-${test.info().project.name}.png`,
    });
    await page.keyboard.press("Enter");
    await expect(finder).toBeHidden();
    await expect(editor.locator("app-pane-editor-file .name")).toHaveText("main.rs");

    // Again from the palette: the one editor is focused.
    await page.keyboard.press("ControlOrMeta+Shift+P");
    await page.locator("app-command-palette").getByRole("combobox").fill("Open Pane Editor");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("tab", { name: /Editor:/ })).toHaveCount(1);

    await page
      .getByRole("tab", { name: /Editor:/ })
      .locator(".close")
      .click();
    await expect(editor).toBeHidden();
    await expect(page.locator("app-terminal-view")).toBeVisible();
    const closed = (await calls(page)).filter((c) => c.command === "pane_close");
    expect(closed).toEqual([]);
    expect(errors()).toEqual([]);
    await expectNoFailures(page);
  },
);
