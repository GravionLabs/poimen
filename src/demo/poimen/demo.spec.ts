// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { parseSettings } from "../../app/core/settings";
import { parseMachineStatus } from "../../app/core/machines";
import { parseStatus } from "../../app/deliver/deliver-status";
import type { IssueDetail } from "../../app/github/issue-model";
import type { PullsResult } from "../../app/github/pulls";
import type { ChangeList } from "../../app/changes/changes";
import { toSnapshot, type WireSnapshot } from "../../app/core/snapshot";
import { NOW, RUN } from "./data";
import { createPoimenDemo } from "./demo";

describe("the poimen demo", () => {
  const demo = createPoimenDemo();

  it("answers the start commands in the shapes the app parses", async () => {
    const settings = parseSettings(await demo.invoke("get_settings"));
    expect(settings.machines.map((m) => m.name)).toEqual(["build-box", "gpu-lab"]);
    const snapshot = toSnapshot(await demo.invoke<WireSnapshot>("snapshot"));
    expect(snapshot.spaces.length).toBeGreaterThan(2);
    // Every terminal sits in a tab of its space.
    for (const t of snapshot.terminals) {
      expect(snapshot.tabs.find((tab) => tab.tab_id === t.tab_id)?.space_id).toBe(t.space_id);
    }
    const machines = (await demo.invoke<unknown[]>("list_machines")).map(parseMachineStatus);
    expect(machines.map((m) => m?.state)).toEqual(["connected", "offline"]);
  });

  it("has a run the Runs view accepts, updated shortly before the fixed clock", () => {
    const run = parseStatus(RUN);
    expect(typeof run).toBe("object");
    if (typeof run === "string") return;
    expect(Date.parse(run.updated)).toBeLessThanOrEqual(NOW);
    expect(NOW - Date.parse(run.updated)).toBeLessThan(5 * 60_000);
    expect(run.needsYou).toBe(true);
  });

  it("answers github_pulls with the viewer and the pull request of the poimen repository", async () => {
    const root = "/Users/demo/code/poimen";
    const result = await demo.invoke<PullsResult>("github_pulls", { dirs: [root, "/elsewhere"] });
    expect(result.viewer).toBe("demo");
    expect(result.repos).toMatchObject([
      { root, repo: "acme/poimen", status: "ok", pulls: [{ number: 1112, author: "alex" }] },
    ]);
  });

  it("answers the detail of an open and of a closed issue", async () => {
    expect(await demo.invoke<IssueDetail>("github_issue_detail", { number: 1110 })).toMatchObject({
      number: 1110,
      title: "[Bug] fix(sidebar): card height jumps while an agent works",
      state: "OPEN",
      labels: ["bug"],
      viewerCanUpdate: true,
    });
    expect(await demo.invoke<IssueDetail>("github_issue_detail", { number: 1101 })).toMatchObject({
      number: 1101,
      title: "[PBI] feat(sidebar): space cards",
      state: "CLOSED",
      labels: ["pbi"],
    });
  });

  it("refuses the detail of an issue it does not know", async () => {
    await expect(demo.invoke("github_issue_detail", { number: 4711 })).rejects.toThrow(
      'no answer for command "github_issue_detail"',
    );
  });

  const root = "/Users/demo/code/poimen";

  it("shows staged files as staged and drops them from the list on commit", async () => {
    const backend = createPoimenDemo();
    const uncommitted = () =>
      backend.invoke<ChangeList>("changes_list", { dir: root, scope: "uncommitted" });
    await backend.invoke("changes_stage", { dir: root, paths: ["angular.json"], stage: true });
    expect((await uncommitted()).files.map((f) => f.staged)).toEqual([true, false, false]);
    await backend.invoke("changes_commit", { dir: root, message: "fix: port" });
    expect((await uncommitted()).files.map((f) => f.path)).toEqual([
      "src/demo/kit/backend.ts",
      "src/demo/tauri.demo.ts",
    ]);
    expect(await backend.invoke("repo_info", { dirs: [root] })).toMatchObject({
      [root]: { dirty: 6, ahead: 4 },
    });
    await backend.invoke("changes_push", { dir: root });
    expect(await backend.invoke("repo_info", { dirs: [root] })).toMatchObject({
      [root]: { ahead: 0 },
    });
  });

  it("refuses a commit without a staged file", async () => {
    await expect(
      createPoimenDemo().invoke("changes_commit", { dir: root, message: "fix: port" }),
    ).rejects.toBe("no changes added to commit");
  });

  it("lists and reads a created pull request", async () => {
    const backend = createPoimenDemo();
    const dir = "/Users/demo/code/billing-api";
    await backend.invoke("changes_push", { dir });
    const args = { dir, base: "main", title: "fix: rounding", body: "Cents.", draft: false };
    expect(await backend.invoke("changes_create_pull_request", args)).toEqual({
      number: 1113,
      url: "https://github.com/acme/billing-api/pull/1113",
    });
    expect(await backend.invoke("changes_pr_state", { dir })).toMatchObject({
      pushed: true,
      existing: { number: 1113 },
    });
    expect(await backend.invoke("branch_pulls", { dirs: [dir] })).toMatchObject({
      [dir]: { number: 1113, state: "open" },
    });
    const listed = await backend.invoke<PullsResult>("github_pulls", { dirs: [dir] });
    expect(listed.repos).toMatchObject([{ repo: "acme/billing-api", pulls: [{ number: 1113 }] }]);
  });

  it("keeps the push and the pull request after a later commit", async () => {
    const backend = createPoimenDemo();
    const dir = "/Users/demo/code/billing-api";
    await backend.invoke("changes_push", { dir });
    const args = { dir, base: "main", title: "fix: rounding", body: "Cents.", draft: false };
    await backend.invoke("changes_create_pull_request", args);
    await backend.invoke("changes_stage", { dir, paths: ["angular.json"], stage: true });
    await backend.invoke("changes_commit", { dir, message: "fix: port" });
    expect(await backend.invoke("changes_pr_state", { dir })).toMatchObject({
      branch: "fix/412-rounding",
      pushed: true,
      existing: { number: 1113 },
    });
    expect(await backend.invoke("repo_info", { dirs: [dir] })).toMatchObject({
      [dir]: { ahead: 1 },
    });
  });

  it("keeps the edited reviewers, labels and assignees of a pull request", async () => {
    const backend = createPoimenDemo();
    const pull = { root, number: 1112 };
    const edit = { removeReviewers: ["demo"], addLabels: ["bug"], addAssignees: ["alex"] };
    await backend.invoke("github_pr_edit", { ...pull, edit });
    expect(await backend.invoke("github_pull_detail", pull)).toMatchObject({
      reviewers: [],
      labels: ["bug"],
      assignees: ["alex"],
    });
  });

  it("refuses the merge of a pull request without an approval", async () => {
    await expect(
      createPoimenDemo().invoke("github_pr_merge", { root, number: 1112 }),
    ).rejects.toEqual({ kind: "other", message: "A review is required before merging." });
  });

  it("lists a created issue under its parent", async () => {
    const backend = createPoimenDemo();
    const issue = { title: "Sub", body: "Part.", labels: [], milestone: null, parent: 1105 };
    expect(await backend.invoke("github_issue_create", { root, issue })).toMatchObject({
      number: 1111,
    });
    expect(await backend.invoke("github_issue_detail", { number: 1105 })).toMatchObject({
      subIssues: [{ number: 1111, title: "Sub" }],
    });
  });

  it("does not overwrite a description that changed since it was loaded", async () => {
    const backend = createPoimenDemo();
    const edit = { body: "New", expectedBody: "Old" };
    expect(await backend.invoke("github_issue_edit", { root, number: 1105, edit })).toEqual({
      status: "conflict",
      current: "An issue of the demo.",
    });
  });

  it("adds a created terminal to the snapshot", async () => {
    const backend = createPoimenDemo();
    expect(await backend.invoke("terminal_create", { spaceId: "s1", cwd: null })).toBe("t-new-1");
    const snapshot = await backend.invoke<WireSnapshot>("snapshot");
    expect(snapshot.terminals?.at(-1)).toMatchObject({
      terminal_id: "t-new-1",
      space_id: "s1",
      cwd: root,
    });
  });

  it("fails a command it has no answer for", async () => {
    await expect(demo.invoke("not_a_command")).rejects.toThrow("not_a_command");
  });
});
