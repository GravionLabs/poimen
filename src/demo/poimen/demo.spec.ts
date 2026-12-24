// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { parseSettings } from "../../app/core/settings";
import { parseMachineStatus } from "../../app/core/machines";
import { parseStatus } from "../../app/deliver/deliver-status";
import type { IssueDetail } from "../../app/github/issue-model";
import type { PullsResult } from "../../app/github/pulls";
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
      { root, repo: "acme/poimen", status: "ok", pulls: [{ number: 1112, author: "demo" }] },
    ]);
  });

  it("answers the detail of an open and of a closed issue", async () => {
    expect(await demo.invoke<IssueDetail>("github_issue_detail", { number: 1110 })).toMatchObject({
      number: 1110,
      title: "[Bug] fix(sidebar): card height jumps while an agent works",
      state: "OPEN",
      labels: ["bug"],
      viewerCanUpdate: false,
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

  it("fails a command it has no answer for", async () => {
    await expect(demo.invoke("not_a_command")).rejects.toThrow("not_a_command");
  });
});
