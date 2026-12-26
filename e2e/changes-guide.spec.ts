// The review guide of the Changes tab: the keys walk its references (#2569).
import { expect, test } from "@playwright/test";
import { startup } from "./fake-base";
import { calls, expectNoFailures, openFake, openPane } from "./support";

const file = (path: string) => ({
  path,
  old_path: null,
  status: "modified",
  additions: 1,
  deletions: 1,
  binary: false,
  staged: false,
  conflicted: false,
});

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
    files: [file("src/a.ts"), file("src/b.ts")],
  },
  changes_file: { state: "text", old: "one\ntwo\n", new: "one\nthree\n" },
  changes_findings: null,
  // The new side of a working tree file is editable: the diff reads it and watches it.
  preview_read: { state: "text", text: "one\nthree\n", size: 10, hash: "h1" },
  preview_watch: null,
  preview_unwatch: null,
  changes_guide: {
    state: "ok",
    head: "1111111",
    stale: false,
    guide: {
      version: 1,
      sha: "1111111",
      source: "write-review-guide",
      summary: "Two steps.",
      steps: [
        { title: "Start here", text: "One.", refs: [{ file: "src/a.ts", line: 1 }] },
        { title: "Then here", text: "Two.", refs: [{ file: "src/b.ts", line: 2 }] },
      ],
    },
  },
  changes_pr_state: { branch: "feat/x", base: "release/next", pushed: false, existing: null },
});

test("n on a step of the review guide opens the next reference", async ({ page }) => {
  await openFake(page, answers());
  await openPane(page, "shell");
  // Out of the terminal, which takes the keys.
  await page.getByRole("button", { name: "Settings", exact: true }).first().focus();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.locator("app-command-palette").getByRole("combobox").fill("Show Changes");
  await page.keyboard.press("Enter");
  const view = page.locator("app-changes-view");
  await view.getByText("Guide", { exact: true }).click();
  await view.getByRole("button", { name: /Start here/ }).click();
  await page.keyboard.press("n");

  await expect(view.getByRole("button", { name: "src/b.ts:2" })).toHaveAttribute(
    "aria-current",
    /.+/,
  );
  await expect
    .poll(async () => (await calls(page)).filter((c) => c.command === "changes_file").at(-1)?.args)
    .toMatchObject({ path: "src/b.ts" });
  await expectNoFailures(page);
});
