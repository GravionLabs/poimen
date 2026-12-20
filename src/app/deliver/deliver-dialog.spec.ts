// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { EditorTabs } from "../core/editor-tabs";
import { AgentRuns } from "../github/agent-runs";
import { issueTarget } from "../github/agent-actions";
import type { Issue } from "../github/issues";
import { DELIVER_PROMPT_KEY } from "./deliver-prompt-memory";
import { UI_STORAGE } from "../core/ui-state";
import { tauri } from "../core/tauri.mock";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { Deliver } from "./deliver";
import { DeliverDialog } from "./deliver-dialog";
import { DeliverLauncher } from "./deliver-launcher";
import type { DeliverPlan } from "./deliver-start";
import { choose, optionLabels, shown } from "../../testing/select";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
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

const PLAN: DeliverPlan = {
  available: true,
  base: null,
  command: "deliver-loop M016",
  error: null,
  tab: "deliver M016",
};
const MILESTONES = [
  {
    root: "/work/app",
    repo: "o/app",
    status: "ok",
    milestones: [{ title: "M017 (0.35.0)" }, { title: "M016 (0.34.0)" }, { title: "Ideas" }],
  },
];
const TRUST = {
  root: "/work/app",
  files: ["/work/app/.poimen/config.json"],
  hash: "h1",
  commands: [{ what: "setup", command: "pnpm install" }],
};

const issues = (...numbers: number[]) =>
  numbers.map((number) =>
    issueTarget("o/app", "/work/app", {
      number,
      title: `Issue ${number}`,
      url: "",
      state: "OPEN",
      labels: [],
      subTotal: 0,
    } as unknown as Issue),
  );
const stored = new Map<string, string>();

async function setup(plan: (args?: Record<string, unknown>) => DeliverPlan = () => PLAN) {
  tauri.reset();
  tauri.answer("deliver_plan", plan);
  tauri.answer("github_milestones", () => MILESTONES);
  tauri.answer("create_space", () => ({ space_id: "s1", created: false }));
  tauri.answer("deliver_start", () => ({ kind: "started", terminal_id: "t9" }));
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: UI_STORAGE,
        useValue: {
          getItem: (key: string) => stored.get(key) ?? null,
          setItem: (key: string, value: string) => void stored.set(key, value),
        },
      },
    ],
  });
  TestBed.overrideComponent(DeliverDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/deliver/deliver-dialog.html", "utf8"),
    },
  });
  // The terminal a start opens exists in the snapshot.
  vi.spyOn(TestBed.inject(SpacesStore), "all").mockReturnValue({
    spaces: [],
    tabs: [],
    terminals: [{ terminal_id: "t9" }],
  } as never);
  const launcher = TestBed.inject(DeliverLauncher);
  const fixture = TestBed.createComponent(DeliverDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 4; i++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
  };
  const field = async (testId: string, value: string) => {
    const el = root.querySelector<HTMLElement>(`[data-testid=${testId}]`)!;
    await choose(el, value, settle);
    expect(shown(el)).toBe(value);
  };
  const toggle = async (testId: string) => {
    root.querySelector<HTMLInputElement>(`[data-testid=${testId}]`)!.click();
    await settle();
  };
  const click = async (testId: string) => {
    root.querySelector<HTMLButtonElement>(`[data-testid=${testId}]`)!.click();
    await settle();
  };
  const text = (testId: string) =>
    root.querySelector(`[data-testid=${testId}]`)?.textContent?.trim() ?? null;
  return { launcher, root, settle, field, toggle, click, text };
}

describe("the Deliver dialog (#746)", () => {
  beforeEach(() => tauri.reset());

  it("takes the focus, Escape closes it and the focus goes back", async () => {
    const opener = focusOpener();
    const { launcher, root, settle } = await setup();
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    expectFocusInside(root);
    press("Escape");
    await settle();
    expect(launcher.opened()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("shows the target, Keep watching off, the base and the exact command", async () => {
    const { launcher, root, settle, text } = await setup();
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    const milestone = root.querySelector("[data-testid=milestone]")!;
    expect(await optionLabels(milestone, settle)).toEqual(["M016", "M017"]);
    expect(shown(milestone)).toBe("M016");
    for (const gone of ["harness", "model", "max"]) {
      expect(root.querySelector(`[data-testid=${gone}]`), gone).toBeNull();
    }
    const watch = root.querySelector<HTMLInputElement>("[data-testid=watch]")!;
    expect(watch.checked).toBe(false);
    expect(watch.getAttribute("aria-describedby")).toBe("deliver-watch-hint");
    expect(text("watch-hint")).toContain(
      "waits for blockers and new ready issues until you stop it",
    );
    expect(text("base")).toBe("Base branch: loop default");
    expect(text("command")).toBe("deliver-loop M016");
    const labels = [...root.querySelectorAll("button")].map((b) => b.textContent!.trim());
    // Cancel first, the one primary last.
    expect(labels).toContain("Cancel");
    expect(labels.at(-1)).toBe("Start loop");
  });

  it("shows the base branch the loop uses", async () => {
    const { launcher, settle, text } = await setup(() => ({ ...PLAN, base: "release/next" }));
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    expect(text("base")).toBe("Base branch: release/next");
  });

  it("sends Keep watching to the plan and to the start, and shows the planned command", async () => {
    const { launcher, field, toggle, click, settle, text } = await setup((args) => {
      const request = args?.["request"] as { target: { name: string }; watch?: boolean };
      const line = `deliver-loop ${request.target.name}${request.watch ? " --watch" : ""}`;
      return { ...PLAN, command: line };
    });
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    await field("milestone", "M017");
    await toggle("watch");
    expect(tauri.calls("deliver_plan").at(-1)).toMatchObject({
      dir: "/work/app",
      request: { target: { kind: "milestone", name: "M017" }, watch: true },
    });
    expect(text("command")).toBe("deliver-loop M017 --watch");
    await click("start");
    await vi.waitFor(() => expect(tauri.calls("deliver_start")).toHaveLength(1));
    expect(tauri.calls("deliver_start")[0]).toMatchObject({
      spaceId: "s1",
      dir: "/work/app",
      decision: null,
      request: { target: { kind: "milestone", name: "M017" }, watch: true },
    });
    expect(launcher.opened()).toBeNull();
    expect(TestBed.inject(Deliver).activeLoop("/work/app")).toEqual({
      kind: "pending",
      terminalId: "t9",
    });
  });

  it("starts nothing while the shown command is not the one of the values", async () => {
    let answer: (plan: DeliverPlan) => void = () => undefined;
    const { launcher, root, settle } = await setup();
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    tauri.answer("deliver_plan", () => new Promise<DeliverPlan>((r) => (answer = r)));
    const watch = root.querySelector<HTMLInputElement>("[data-testid=watch]")!;
    watch.click();
    await settle();
    const start = root.querySelector<HTMLButtonElement>("[data-testid=start]")!;
    expect(start.disabled).toBe(true);
    answer({ ...PLAN, command: "deliver-loop M016 --watch" });
    await settle();
    expect(start.disabled).toBe(false);
  });

  it("starts for the marked issues", async () => {
    const { launcher, click, settle, root } = await setup(() => ({
      ...PLAN,
      command: "deliver-loop 12 15",
    }));
    launcher.openIssues(issues(12, 15));
    await settle();
    expect(root.querySelector<HTMLInputElement>("[data-testid=issues]")!.value).toBe("#12, #15");
    await click("start");
    await vi.waitFor(() => expect(tauri.calls("deliver_start")).toHaveLength(1));
    expect(tauri.calls("deliver_start")[0]).toMatchObject({
      request: { target: { kind: "issues", numbers: [12, 15] } },
    });
  });

  it("offers only the prompt without deliver-loop, and says what is missing", async () => {
    const { launcher, root, settle, text } = await setup(() => ({ ...PLAN, available: false }));
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    expect(text("missing")).toContain("/skills-manage delivery");
    expect(root.querySelector("[data-testid=way]")).toBeNull();
    expect(root.querySelector("[data-testid=start]")).toBeNull();
    expect(root.querySelector("[data-testid=prompt]")).not.toBeNull();
    expect(root.querySelector("[data-testid=start-agent]")).not.toBeNull();
  });

  it("refuses a second start while a loop runs and points to the run", async () => {
    const { launcher, root, settle, click, text } = await setup();
    const deliver = TestBed.inject(Deliver);
    vi.spyOn(deliver, "activeLoop").mockReturnValue({ kind: "running" });
    const reveal = vi.spyOn(deliver, "reveal").mockReturnValue(true);
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    expect(text("refusal")).toContain("already running");
    expect(root.querySelector("[data-testid=start]")).toBeNull();
    await click("show-run");
    expect(reveal).toHaveBeenCalledWith("/work/app");
    expect(launcher.opened()).toBeNull();
    // Not even a direct call starts it.
    expect(await launcher.start("/work/app", { target: { kind: "milestone", name: "M016" } })).toBe(
      false,
    );
    expect(tauri.calls("deliver_start")).toHaveLength(0);
  });

  it("refuses a start whose terminal exists and whose run file has not appeared", async () => {
    const { launcher, settle, text } = await setup();
    const deliver = TestBed.inject(Deliver);
    vi.spyOn(TestBed.inject(SpacesStore), "all").mockReturnValue({
      spaces: [],
      tabs: [],
      terminals: [{ terminal_id: "t9" }],
    } as never);
    deliver.markLaunched("/work/app", "t9");
    await launcher.openMilestone("/work/app", "M016");
    await settle();
    expect(text("refusal")).toContain("just started");
  });

  it("opens no start when the repository has no open milestone", async () => {
    const { launcher } = await setup();
    tauri.answer("github_milestones", () => []);
    expect(await launcher.openMilestone("/work/app")).toBe(false);
    expect(launcher.opened()).toBeNull();
  });
});

describe("the trust path of a loop start (#746)", () => {
  const request = { target: { kind: "milestone", name: "M016" } } as const;

  it("asks first for an untrusted project and starts only after the answer", async () => {
    const { launcher } = await setup();
    tauri.answer("deliver_start", (args) =>
      args?.["decision"] ? { kind: "started", terminal_id: "t9" } : { kind: "ask", request: TRUST },
    );
    await launcher.start("/work/app", request);
    await vi.waitFor(() => expect(TestBed.inject(SpaceActions).trust()).not.toBeNull());
    expect(tauri.calls("deliver_start")).toHaveLength(1);
    expect(tauri.calls("deliver_start")[0]).toMatchObject({ decision: null });
    expect(TestBed.inject(Deliver).activeLoop("/work/app")).toBeUndefined();
    await TestBed.inject(SpaceActions).answerTrust("trust");
    expect(tauri.calls("deliver_start")).toHaveLength(2);
    expect(tauri.calls("deliver_start")[1]).toMatchObject({
      decision: { kind: "trust", hash: "h1" },
    });
    expect(TestBed.inject(Deliver).activeLoop("/work/app")).toMatchObject({ kind: "pending" });
  });

  it("starts nothing when the trust is cancelled", async () => {
    const { launcher } = await setup();
    tauri.answer("deliver_start", () => ({ kind: "ask", request: TRUST }));
    await launcher.start("/work/app", request);
    await vi.waitFor(() => expect(TestBed.inject(SpaceActions).trust()).not.toBeNull());
    await TestBed.inject(SpaceActions).answerTrust("cancel");
    expect(tauri.calls("deliver_start")).toHaveLength(1);
    expect(TestBed.inject(Deliver).activeLoop("/work/app")).toBeUndefined();
  });

  it("asks for a new space's trust through create_space before the loop", async () => {
    const { launcher } = await setup();
    tauri.answer("create_space", (args) =>
      args?.["decision"]
        ? { space_id: "s1", created: true }
        : { space_id: "", created: false, trust: TRUST },
    );
    await launcher.start("/work/app", request);
    await vi.waitFor(() => expect(TestBed.inject(SpaceActions).trust()).not.toBeNull());
    expect(tauri.calls("deliver_start")).toHaveLength(0);
    await TestBed.inject(SpaceActions).answerTrust("trust");
    await vi.waitFor(() => expect(tauri.calls("deliver_start")).toHaveLength(1));
  });

  it("notes a missing command instead of starting", async () => {
    const { launcher } = await setup();
    tauri.answer("deliver_start", () => ({ kind: "missing" }));
    const notify = vi.spyOn(TestBed.inject(SpaceActions), "notify");
    await launcher.start("/work/app", request);
    await vi.waitFor(() => expect(notify).toHaveBeenCalled());
    expect(notify.mock.calls[0]![0]).toContain("/skills-manage delivery");
    expect(TestBed.inject(Deliver).activeLoop("/work/app")).toBeUndefined();
  });

  it("opens the Runs view for Show run", async () => {
    const { launcher } = await setup();
    launcher.showRun("/work/app");
    expect(TestBed.inject(EditorTabs).tabs().length).toBeGreaterThan(0);
  });
});

describe("Agent with prompt in the Deliver dialog (#2107)", () => {
  beforeEach(() => stored.clear());

  const preset = (id: string, on: string, batch: string, prompt: string) => ({
    id,
    label: id,
    on,
    batch,
    prompt,
    source: "user",
  });

  async function open(target: "issues" | "milestone" = "issues") {
    const ui = await setup(() => ({ ...PLAN, available: false, base: "release/next" }));
    tauri.answer("github_milestones", () => MILESTONES);
    tauri.answer("get_agent_actions", () => ({
      actions: [
        preset("all", "issue", "once", "Implement {nrs} against {base}"),
        preset("one", "issue", "each", "Fix {nr}"),
        preset("ms", "milestone", "each", "Deliver {milestone}"),
      ],
    }));
    tauri.answer("get_harnesses", () => [
      { id: "claude", available: true, models: ["opus"] },
      { id: "gone", available: false, models: [] },
    ]);
    tauri.answer("agent_prompt_plan", (args) => {
      const start = args?.["start"] as { prompt: string };
      if (start.prompt.includes("{bogus}")) throw "unknown placeholder {bogus}";
      return [{ kind: "claude", args: [start.prompt] }];
    });
    tauri.answer("terminal_create", () => "t9");
    tauri.answer("agent_start", () => null);
    tauri.answer("limits_start_gate", () => null);
    if (target === "issues") ui.launcher.openIssues(issues(12, 15));
    else await ui.launcher.openMilestone("/work/app", "M016");
    await ui.settle();
    const prompt = () => ui.root.querySelector<HTMLTextAreaElement>("[data-testid=prompt]")!;
    const type = async (value: string) => {
      prompt().value = value;
      prompt().dispatchEvent(new Event("input"));
      await ui.settle();
    };
    const start = () => ui.root.querySelector<HTMLButtonElement>("[data-testid=start-agent]")!;
    return { ...ui, prompt, type, start };
  }

  it("shows an unknown placeholder and starts nothing", async () => {
    const { type, start, text } = await open();
    expect(start().disabled).toBe(true);
    await type("Do {bogus}");
    expect(text("invalid")).toBe("unknown placeholder {bogus}");
    expect(start().disabled).toBe(true);
    await type("Do {nrs}");
    await vi.waitFor(() => expect(start().disabled).toBe(false));
    expect(text("invalid")).toBeNull();
  });

  it("starts one agent for all issues, badges their rows and remembers the values", async () => {
    const { type, field, click, launcher } = await open();
    await type("Implement {nrs}");
    await field("harness", "claude");
    await field("model", "opus");
    await click("start-agent");
    await vi.waitFor(() => expect(tauri.calls("agent_start")).toHaveLength(1));
    expect(tauri.calls("agent_prompt_plan").at(-1)).toMatchObject({
      start: {
        prompt: "Implement {nrs}",
        repo: "o/app",
        base: "release/next",
        milestone: null,
        numbers: [12, 15],
        harness: "claude",
        model: "opus",
      },
    });
    expect(tauri.calls("agent_start")[0]).toMatchObject({
      terminalId: "t9",
      name: "Deliver #12 #15",
      args: ["Implement {nrs}"],
    });
    expect(tauri.calls("deliver_start")).toHaveLength(0);
    expect(launcher.opened()).toBeNull();
    await vi.waitFor(() =>
      expect(
        TestBed.inject(AgentRuns)
          .runs()
          .map((r) => r.numbers),
      ).toEqual([[12, 15]]),
    );
    expect(JSON.parse(stored.get(DELIVER_PROMPT_KEY)!)).toEqual({
      "/work/app": {
        prompt: "Implement {nrs}",
        harness: "claude",
        model: "opus",
        where: "root",
      },
    });
  });

  it("fills the last values of the repository", async () => {
    stored.set(
      DELIVER_PROMPT_KEY,
      JSON.stringify({ "/work/app": { prompt: "Again {nrs}", where: "worktree" } }),
    );
    const { prompt, root } = await open();
    expect(prompt().value).toBe("Again {nrs}");
    expect(shown(root.querySelector<HTMLElement>("[data-testid=where]")!)).toBe("Worktree");
  });

  it("offers the once actions as presets for issues, which fill the prompt", async () => {
    const { root, settle, prompt } = await open();
    const preset = root.querySelector<HTMLElement>("[data-testid=preset]")!;
    expect(await optionLabels(preset, settle)).toEqual(["all"]);
    await choose(preset, "all", settle);
    expect(prompt().value).toBe("Implement {nrs} against {base}");
  });

  it("starts a milestone agent in a worktree of the milestone, with no run badge", async () => {
    const { root, settle, field, click } = await open("milestone");
    tauri.answer("branch_worktree", () => ({ path: "/work/app-m016" }));
    tauri.answer("create_space", () => ({ space_id: "s2", created: false }));
    const preset = root.querySelector<HTMLElement>("[data-testid=preset]")!;
    expect(await optionLabels(preset, settle)).toEqual(["ms"]);
    await choose(preset, "ms", settle);
    await field("where", "Worktree");
    await click("start-agent");
    await vi.waitFor(() => expect(tauri.calls("agent_start")).toHaveLength(1));
    expect(tauri.calls("branch_worktree")[0]).toEqual({
      repoDir: "/work/app",
      branch: "deliver/m016",
      base: "origin/release/next",
    });
    expect(tauri.calls("agent_prompt_plan").at(-1)).toMatchObject({
      start: { milestone: "M016", numbers: [], repo: "o/app" },
    });
    expect(TestBed.inject(AgentRuns).runs()).toEqual([]);
  });
});
