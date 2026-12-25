// A multi-repo task space (#1907, ADR 0029): a snapshot whose space has `repos` fills the card, the Changes
// tab and the cleanup entry of the space menu.
import { expect, test } from "@playwright/test";
import { SNAPSHOT, SPACE, startup } from "./fake-base";
import { calls, expectNoFailures, openFake, openPane } from "./support";

const FOLDER = "/tasks/feat-x";
const REPOS = ["billing-api", "web-client"].map((repo) => ({
  owner: "acme",
  repo,
  path: `${FOLDER}/${repo}`,
  branch: "feat/x",
  base: "main",
}));

const answers = () => ({
  ...startup({
    ...SNAPSHOT,
    spaces: [{ ...SPACE, label: "feat/x", cwd: FOLDER, repos: REPOS }],
    terminals: SNAPSHOT.terminals.map((t) => ({ ...t, cwd: FOLDER })),
  }),
  repo_info: {
    [REPOS[0].path]: { branch: "feat/x", worktree: true, dirty: 2, ahead: 1, behind: 0 },
    [REPOS[1].path]: { branch: "feat/x", worktree: true, dirty: 0, ahead: 0, behind: 0 },
  },
  open_terminal: { id: 1 },
  terminal_resize: null,
  terminal_input: null,
  tab_focus: null,
  close_terminal: null,
  changes_list: { base: "main", scope: "base", from: "abc", files: [] },
  changes_findings: null,
  changes_guide: null,
  changes_pr_state: { branch: "feat/x", base: "main", pushed: false, existing: null },
  multi_task_cleanup_plan: {
    folder: FOLDER,
    repos: REPOS.map(({ owner, repo, path, branch }) => ({
      owner,
      repo,
      path,
      branch,
      merged: 12,
      mergeError: null,
      unpushed: 0,
      teardown: "none",
      gone: false,
      blocked: null,
    })),
    blocked: null,
    spaces: ["s1"],
  },
});

test("a space with repositories shows them on its card, in the Changes tab and in the cleanup", async ({
  page,
}) => {
  const errors = await openFake(page, answers());
  const card = page.locator("app-space-card").filter({ hasText: "billing-api" });
  await expect(card).toContainText("web-client");

  await openPane(page, "shell");
  // Out of the terminal, which takes the keys.
  await page.getByRole("button", { name: "Settings", exact: true }).first().focus();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.locator("app-command-palette").getByRole("combobox").fill("Show Changes");
  await page.keyboard.press("Enter");
  const changes = page.locator("app-changes-repos");
  await expect(changes.getByText("2 repositories")).toBeVisible();
  await expect(changes.getByRole("button", { name: "Hide billing-api" })).toBeVisible();
  await expect(changes.getByRole("button", { name: "Hide web-client" })).toBeVisible();
  await expect(changes.getByRole("button", { name: "Create pull requests..." })).toBeVisible();

  await card.locator("header.head").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Clean up task…" }).click();
  const dialog = page.getByRole("dialog", { name: "Clean up task feat-x" });
  await expect(dialog).toContainText("acme/billing-api (feat/x)");
  await expect(dialog).toContainText("acme/web-client (feat/x)");
  await expect(dialog.getByRole("button", { name: "Remove task" })).toBeVisible();
  expect((await calls(page)).find((c) => c.command === "multi_task_cleanup_plan")?.args).toEqual({
    folder: FOLDER,
    repos: REPOS,
  });

  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});
