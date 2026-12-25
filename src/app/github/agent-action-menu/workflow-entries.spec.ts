// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { GhAwCloud } from "../../core/gh-aw-cloud";
import { SpacesStore } from "../../core/spaces-store";
import { tauri } from "../../core/tauri.mock";
import type { ScriptRow } from "../../core/scripts";
import { AgentActions, type ActionTarget } from "../agent-actions";
import { AgentActionMenu } from "./agent-action-menu";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const target = (over: Partial<ActionTarget>): ActionTarget => ({
  kind: "issue",
  repo: "o/app",
  root: "/work/app",
  number: 12,
  title: "t",
  url: "",
  branch: "",
  base: "",
  level: null,
  labels: [],
  hasChildren: false,
  checks: null,
  conflicting: false,
  crossRepo: false,
  state: "open",
  review: null,
  ...over,
});

const workflow = (name: string, over: Partial<ScriptRow> = {}): ScriptRow => ({
  path: `/work/app/.github/workflows/${name}.md`,
  fileName: `${name}.md`,
  name,
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: "trusted",
  needsScheduleConsent: false,
  droppedTools: [],
  inputs: [],
  usesFile: false,
  usesSelection: false,
  ghAw: true,
  needsEvent: true,
  ...over,
});

const PR_ONLY = "${{ github.event.pull_request.number }} has no value: the run is for an issue";
const ISSUE_ONLY = "${{ github.event.issue.number }} has no value: the run is for a pull request";
const ROWS = [
  workflow("triage", { pullRefusal: ISSUE_ONLY }),
  workflow("review", { trust: "untrusted", issueRefusal: PR_ONLY }),
  { ...workflow("plain-script"), ghAw: false },
];

async function openMenu(
  targets: ActionTarget[],
  { rows = ROWS, cwd = "/work/app" }: { rows?: ScriptRow[]; cwd?: string } = {},
) {
  tauri.reset();
  tauri.answer("get_agent_actions", () => ({ actions: [] }));
  tauri.answer("task_modes", () => ({ modes: [] }));
  tauri.answer("scripts_list", () => ({ project: rows, user: [], errors: [] }));
  tauri.answer("scripts_run", () => ({
    status: "ask",
    name: "review",
    path: "",
    text: "",
    hash: "h",
    changed: false,
    trusted: false,
    schedule: null,
  }));
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          snapshot: signal({
            spaces: [{ space_id: "s1", label: "app", cwd }],
            tabs: [],
            terminals: [],
          }),
          refresh: () => Promise.resolve(),
        },
      },
    ],
  });
  TestBed.overrideComponent(AgentActionMenu, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/github/agent-action-menu/agent-action-menu.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(AgentActionMenu);
  TestBed.inject(AgentActions).openMenu(targets, 10, 10);
  for (let i = 0; i < 3; i++) {
    fixture.detectChanges();
    await fixture.whenStable();
  }
  const el = fixture.nativeElement as HTMLElement;
  return {
    el,
    entries: () => [...el.querySelectorAll<HTMLElement>("[data-testid=menu-workflow]")],
  };
}

const runs = () => tauri.invoke.mock.calls.filter(([command]) => command === "scripts_run");

describe("gh-aw workflows in the agent action menu", () => {
  it.each([
    ["issue", "triage", "review", PR_ONLY],
    ["pr", "review", "triage", ISSUE_ONLY],
  ] as const)(
    "lists the workflows with their trust state for %s and disables the other kind",
    async (kind, runnable, refused, reason) => {
      const { entries } = await openMenu([target({ kind })]);
      expect(entries().map((e) => e.querySelector(".label")?.textContent?.trim())).toEqual([
        "triage",
        "review",
      ]);
      expect(entries().map((e) => e.querySelector(".shortcut")?.textContent)).toEqual([
        "trusted",
        "untrusted",
      ]);
      const by = (name: string) => entries().find((e) => e.textContent?.includes(name))!;
      expect(by(runnable).getAttribute("aria-disabled")).toBeNull();
      expect(by(refused).getAttribute("title")).toBe(reason);
    },
  );

  it.each([
    ["issue", "triage"],
    ["pr", "review"],
  ] as const)("runs the workflow on the chosen %s", async (kind, name) => {
    const { entries } = await openMenu([target({ kind })]);
    entries()
      .find((e) => e.textContent?.includes(name))!
      .click();
    await vi.waitFor(() => expect(runs()).toHaveLength(1));
    expect(runs()[0][1]).toMatchObject({
      spaceId: "s1",
      dir: "/work/app",
      place: "workflows",
      file: `${name}.md`,
      event: { kind, repo: "o/app", number: 12 },
    });
  });

  it("offers a trial per workflow with the URL of the chosen item", async () => {
    const url = "https://github.com/o/app/issues/12";
    const { el } = await openMenu([target({ url })]);
    tauri.answer("gh_aw_cloud_info", () => ({ repo: "o/app", trialRepo: "me/gh-aw-trial" }));
    const trials = [...el.querySelectorAll<HTMLElement>("[data-testid=menu-workflow-trial]")];
    expect(trials.map((e) => e.querySelector(".label")?.textContent?.trim())).toEqual([
      "Try triage in a scratch repository…",
      "Try review in a scratch repository…",
    ]);
    trials[0]!.click();
    await vi.waitFor(() => expect(TestBed.inject(GhAwCloud).ask()).not.toBeNull());
    expect(TestBed.inject(GhAwCloud).ask()).toMatchObject({
      kind: "trial",
      file: "triage.md",
      spaceId: "s1",
      triggerContext: url,
    });
  });

  it("neither lists nor reads workflows for an Azure DevOps pull request", async () => {
    const { entries } = await openMenu([target({ kind: "pr", azure: true })]);
    expect(entries()).toEqual([]);
    expect(tauri.calls("scripts_list")).toEqual([]);
  });

  it("does not start a refused workflow", async () => {
    const { entries } = await openMenu([target({})]);
    entries()
      .find((e) => e.textContent?.includes("review"))!
      .click();
    await Promise.resolve();
    expect(runs()).toEqual([]);
  });

  it.each([
    ["without a space of the repository", [target({})], { cwd: "/work/other" }],
    ["without gh-aw workflows", [target({})], { rows: [] }],
    ["for several rows", [target({}), target({ number: 13 })], {}],
  ])("shows no entry %s", async (_, targets, options) => {
    const { entries } = await openMenu(targets, options);
    expect(entries()).toEqual([]);
  });
});
