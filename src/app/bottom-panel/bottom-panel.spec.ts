// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { DeferBlockState, TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "../core/editor-tabs";
import type { Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { Deliver } from "../deliver/deliver";
import { TaskLog } from "../core/task-log";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { Subagents } from "../core/transcripts";
import { parseStatus, type DeliverCard, type DeliverStatus } from "../deliver/deliver-status";
import { By } from "@angular/platform-browser";
import { buildRunFlow, type RunFlow, type RunFlowNode } from "../core/run-flow";
import { BottomPanel } from "./bottom-panel";
import { FlowView } from "./flow-view";
import { choose, optionLabels, shown } from "../../testing/select";

const named = "Claude Code, GitHub Copilot CLI and Codex CLI";

const pane = (over: Partial<Terminal>): Terminal => ({
  terminal_id: "w1:p1",
  tab_id: "w1:t1",
  space_id: "w1",
  agent_status: "unknown",
  ...over,
});

describe("BottomPanel empty states", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  /** Renders the panel on `tab` with the active tab on `panes` (one pane) and `supported`. */
  function render(
    tab: "output" | "flow" | "events",
    active: Terminal | undefined,
    supported: boolean,
    cards = signal<DeliverCard[]>([]),
    agents: { agent_id: string; description: string }[] = [],
    others: Terminal[] = [],
    bridge?: object,
  ) {
    const eventsAll = signal<Record<string, string>>({});
    const ui = {
      panelTab: signal(tab),
      panelHeight: signal(200),
      setPanelHeight: vi.fn((height: number) => ui.panelHeight.set(height)),
      togglePanel: vi.fn(),
      eventColumns: signal({ time: 80, task: 80, result: 80 }),
      eventsAll,
      setEventsAll: (root: string, key: string | null) =>
        eventsAll.update((all) => {
          const next = { ...all };
          if (key) next[root] = key;
          else delete next[root];
          return next;
        }),
    };
    const subagents = {
      supported: signal(supported),
      agents: signal(agents),
      items: signal([]),
      paneId: signal(null),
      selected: signal(null),
      selectedId: signal(agents[0]?.agent_id ?? null),
      pick: vi.fn(),
    };
    const panes = new Map([...(active ? [active] : []), ...others].map((p) => [p.terminal_id, p]));
    TestBed.resetTestingModule();
    // The panel's template is read from its file, as the build would resolve it.
    // The flow view is only rendered once the Flow tab has a followed agent; a stub keeps it out.
    TestBed.overrideComponent(FlowView, {
      set: { template: "", templateUrl: undefined, styleUrl: undefined },
    });
    TestBed.overrideComponent(BottomPanel, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/bottom-panel/bottom-panel.html", "utf8"),
      },
    });
    TestBed.configureTestingModule({
      providers: [
        ...(bridge ? [{ provide: TauriBridge, useValue: bridge }] : []),
        { provide: UiState, useValue: ui },
        { provide: Subagents, useValue: subagents },
        {
          provide: EditorTabs,
          useValue: {
            activeId: signal(active ? active.terminal_id : null),
            openFlow: vi.fn(),
          },
        },
        {
          provide: Deliver,
          useValue: { cards, openUrl: vi.fn(), tokensOf: signal(() => null) },
        },
        { provide: TaskLog, useValue: { lines: signal([]) } },
        {
          provide: SpacesStore,
          useValue: {
            panes: signal(panes),
            snapshot: signal({ spaces: [{ space_id: "w1", label: "Alpha" }] }),
          },
        },
      ],
    });
    const fixture = TestBed.createComponent(BottomPanel);
    fixture.detectChanges();
    return {
      fixture,
      ui,
      subagents,
      text: () =>
        (fixture.nativeElement as HTMLElement).querySelector(".empty")?.textContent?.trim(),
      show: (next: "output" | "flow" | "events") => {
        ui.panelTab.set(next);
        fixture.detectChanges();
      },
    };
  }

  it("resizes its height with the Helix splitter", () => {
    const { fixture, ui } = render("output", undefined, true);
    const splitter = (fixture.nativeElement as HTMLElement).querySelector("hx-splitter")!;
    expect(splitter.getAttribute("aria-label")).toBe("Resize panel");
    expect(splitter.getAttribute("aria-orientation")).toBe("horizontal");
    const send = (event: Event) => {
      splitter.dispatchEvent(event);
      fixture.detectChanges();
      return ui.panelHeight();
    };
    const key = (name: string, shiftKey = false) =>
      send(new KeyboardEvent("keydown", { key: name, shiftKey }));
    expect(key("ArrowUp")).toBe(210);
    expect(key("ArrowDown", true)).toBe(170);
    // The splitter captures the pointer: 1 is the mouse, the only one jsdom counts as active.
    const pointer = (type: string, clientY: number) =>
      send(new PointerEvent(type, { pointerId: 1, clientY }));
    // The panel is below the splitter: dragging up grows it, down to the minimum height.
    pointer("pointerdown", 500);
    expect(pointer("pointermove", 450)).toBe(220);
    expect(pointer("pointermove", 900)).toBe(80);
  });

  it("names the harnesses on the Output tab", () => {
    const panel = render("output", pane({ agent: "gemini" }), false);
    expect(panel.text()).toBe(
      `Subagent output is available for ${named} agents. This pane does not run one.`,
    );
  });

  it("picks a subagent from the select of the Output tab", async () => {
    const panel = render("output", pane({ agent: "claude" }), true, signal<DeliverCard[]>([]), [
      { agent_id: "a1", description: "first" },
      { agent_id: "a2", description: "second" },
    ]);
    const select = (panel.fixture.nativeElement as HTMLElement).querySelector("hx-select")!;
    const settle = () => panel.fixture.detectChanges();
    const labels = await optionLabels(select, settle);
    expect(labels).toEqual([expect.stringContaining("first"), expect.stringContaining("second")]);
    expect(shown(select)).toBe(labels[0]);
    await choose(select, labels[1], settle);
    expect(panel.subagents.pick.mock.calls).toEqual([["a2"]]);
  });

  it("names the harnesses on the Flow tab", () => {
    const panel = render("flow", pane({}), false);
    panel.show("flow");
    expect(panel.text()).toBe("No agent in Alpha to follow");
  });

  it("follows the agent of the space while a shell tab is active", () => {
    const agent = pane({
      terminal_id: "w1:p2",
      agent: "claude",
      label: "builder",
      agent_status: "working",
      agent_session: { value: "s1" },
    });
    const panel = render("flow", pane({}), true, signal<DeliverCard[]>([]), [], [agent]);
    expect(panel.text()).toBeUndefined();
    const el = panel.fixture.nativeElement as HTMLElement;
    expect(el.querySelector("[data-testid=followed]")?.textContent).toContain("builder");
  });

  it("switches between the agents of the space with the picker", async () => {
    const mk = (id: string, label: string, since: number) =>
      pane({
        terminal_id: id,
        agent: "claude",
        label,
        agent_status_since: since,
        agent_session: { value: id },
      });
    const panel = render(
      "flow",
      pane({}),
      true,
      signal<DeliverCard[]>([]),
      [],
      [mk("w1:p2", "older", 1), mk("w1:p3", "newer", 2)],
    );
    const select = (panel.fixture.nativeElement as HTMLElement).querySelector("hx-select")!;
    const settle = () => panel.fixture.detectChanges();
    const labels = await optionLabels(select, settle);
    expect(labels).toHaveLength(2);
    expect(shown(select)).toContain("newer");
    await choose(
      select,
      labels.find((l) => l.includes("older"))!,
      settle,
    );
    expect(shown(select)).toContain("older");
  });

  describe("run graph of a script pane (#1695)", () => {
    const ev = (type: string, task: string, extra: Record<string, unknown> = {}) => ({
      type,
      tone: "neutral",
      task,
      ts: "2026-12-05T10:00:00.000Z",
      ...extra,
    });
    const card = (events: unknown[]): DeliverCard => {
      const status = parseStatus({
        v: 1,
        run: "a",
        status: "running",
        tasks: [],
        finished: {},
        attentions: [],
        needsYou: false,
        links: [],
        updated: new Date().toISOString(),
        tone: "neutral",
        host: { "poimen.terminal": "w1:p1" },
        events,
      });
      if (typeof status === "string") throw new Error(status);
      return { root: "/repo", run: "a", state: { kind: "ok", status } };
    };
    // The specs run without the signal-input transform: the input is read where the panel binds it.
    const nodeCount = (panel: ReturnType<typeof render>) => {
      expect(panel.fixture.debugElement.query(By.directive(FlowView))).not.toBeNull();
      const bound = (
        panel.fixture.componentInstance as unknown as {
          flowRun: () => { status: DeliverStatus; root: string } | null;
        }
      ).flowRun();
      return bound ? buildRunFlow(bound.status, bound.root, Date.now()).nodes.length : -1;
    };

    it("draws the run for a script pane and grows with new events", async () => {
      const cards = signal([card([ev("task.started", "t1", { subject: "PBI one" })])]);
      const panel = render("flow", pane({ cwd: "/repo" }), false, cards);
      expect(panel.text()).toBeUndefined();
      const [block] = await panel.fixture.getDeferBlocks();
      await block!.render(DeferBlockState.Complete);
      expect(nodeCount(panel)).toBe(2);
      cards.set([
        card([
          ev("task.started", "t1", { subject: "PBI one" }),
          ev("step.started", "t1", { step: "implement" }),
        ]),
      ]);
      panel.fixture.detectChanges();
      expect(nodeCount(panel)).toBe(3);
    });

    it("watches the session of an expanded worker and stops on collapse (#1696)", async () => {
      const calls: [string, Record<string, unknown> | undefined][] = [];
      const worker = (handle: string) => [
        ev("deliver.worker", "t1", {
          step: "implement",
          worker: { name: handle, role: "implement", handle },
        }),
        ev("deliver.session", "t1", {
          workerSession: {
            handle,
            harness: "claude",
            id: `s-${handle}`,
            cwd: "/w",
          },
        }),
      ];
      const cards = signal([
        card([ev("task.started", "t1"), ...worker("w-one"), ...worker("w-two")]),
      ]);
      const panel = render("flow", pane({ cwd: "/repo" }), false, cards, [], [], {
        invoke: (command: string, args?: Record<string, unknown>) => {
          calls.push([command, args]);
          return Promise.resolve(true);
        },
        listen: () => Promise.resolve(() => undefined),
      });
      const [block] = await panel.fixture.getDeferBlocks();
      await block!.render(DeferBlockState.Complete);
      const view = panel.fixture.debugElement.query(By.directive(FlowView))
        .componentInstance as unknown as {
        runGraph: () => RunFlow;
        toggleWorker: (node: RunFlowNode) => void;
      };
      const [one, two] = view.runGraph().nodes.filter((n) => n.kind === "worker");
      const settle = async () => {
        panel.fixture.detectChanges();
        await panel.fixture.whenStable();
      };
      const of = (command: string) => calls.filter(([c]) => c === command).map(([, a]) => a!);

      expect(of("subagents_watch")).toEqual([]);
      view.toggleWorker(one!);
      view.toggleWorker(two!);
      await settle();
      const watches = of("subagents_watch");
      expect(watches.map((a) => a["session"])).toEqual([
        { harness: "claude", id: "s-w-one", cwd: "/w" },
        { harness: "claude", id: "s-w-two", cwd: "/w" },
      ]);
      expect(watches[0]!["key"]).not.toBe(watches[1]!["key"]);

      view.toggleWorker(one!);
      await settle();
      expect(of("subagents_unwatch")).toEqual([{ key: watches[0]!["key"] }]);

      // Closing the view stops what is still expanded.
      panel.show("events");
      await settle();
      expect(of("subagents_unwatch")).toEqual([
        { key: watches[0]!["key"] },
        { key: watches[1]!["key"] },
      ]);
    });

    it.each([
      ["claude", "Claude Code"],
      ["copilot", "GitHub Copilot CLI"],
      ["codex", "Codex CLI"],
    ])("labels a worker of %s with the name of its harness", async (harness, name) => {
      const cards = signal([
        card([
          ev("task.started", "t1"),
          ev("deliver.worker", "t1", {
            worker: { name: "w-one", role: "implement", handle: "w-one" },
          }),
          ev("deliver.session", "t1", {
            workerSession: { handle: "w-one", harness, id: "s-1", cwd: "/w" },
          }),
        ]),
      ]);
      const panel = render("flow", pane({ cwd: "/repo" }), false, cards, [], [], {
        invoke: () => Promise.resolve(true),
        listen: () => Promise.resolve(() => undefined),
      });
      const [block] = await panel.fixture.getDeferBlocks();
      await block!.render(DeferBlockState.Complete);
      const view = panel.fixture.debugElement.query(By.directive(FlowView))
        .componentInstance as unknown as {
        runGraph: () => RunFlow;
        workers: () => ReadonlyMap<string, { main: { type: string } | null }>;
        toggleWorker: (node: RunFlowNode) => void;
      };
      const node = view.runGraph().nodes.find((n) => n.kind === "worker")!;
      view.toggleWorker(node);
      expect(view.workers().get(node.id)?.main?.type).toBe(name);
    });

    it("offers a retry when the watch of a worker fails (#1696)", async () => {
      let watches = 0;
      const cards = signal([
        card([
          ev("task.started", "t1"),
          ev("deliver.worker", "t1", {
            worker: { name: "w-one", role: "implement", handle: "w-one" },
          }),
          ev("deliver.session", "t1", {
            workerSession: { handle: "w-one", harness: "claude", id: "s-1", cwd: "/w" },
          }),
        ]),
      ]);
      const panel = render("flow", pane({ cwd: "/repo" }), false, cards, [], [], {
        invoke: (command: string) => {
          if (command !== "subagents_watch") return Promise.resolve(true);
          return ++watches === 1 ? Promise.reject(new Error("boom")) : Promise.resolve(true);
        },
        listen: () => Promise.resolve(() => undefined),
      });
      const [block] = await panel.fixture.getDeferBlocks();
      await block!.render(DeferBlockState.Complete);
      const view = panel.fixture.debugElement.query(By.directive(FlowView))
        .componentInstance as unknown as {
        runGraph: () => RunFlow;
        workers: () => ReadonlyMap<string, { state: string }>;
        toggleWorker: (node: RunFlowNode) => void;
        retryWorker: (node: RunFlowNode) => void;
      };
      const node = view.runGraph().nodes.find((n) => n.kind === "worker")!;

      const state = () => view.workers().get(node.id)?.state;

      view.toggleWorker(node);
      // No answer yet: no waiting text to flash.
      expect(state()).toBe("loading");
      await vi.waitFor(() => expect(state()).toBe("failed"));

      view.retryWorker(node);
      await vi.waitFor(() => expect(state()).toBe("ready"));
      expect(watches).toBe(2);
    });

    it("draws the own running run while an agent works in the terminal (#2068)", async () => {
      const cards = signal([card([ev("task.started", "t1", { subject: "PBI one" })])]);
      const active = pane({
        cwd: "/repo",
        hook_agent: "claude",
        agent_session: { value: "s1" },
      });
      const panel = render("flow", active, true, cards);
      const [block] = await panel.fixture.getDeferBlocks();
      await block!.render(DeferBlockState.Complete);
      expect(nodeCount(panel)).toBe(2);
    });

    it("keeps the empty text for a pane without a run", () => {
      const panel = render("flow", pane({ cwd: "/repo" }), false, signal<DeliverCard[]>([]));
      expect(panel.text()).toBeDefined();
      expect(panel.fixture.debugElement.query(By.directive(FlowView))).toBeNull();
    });
  });

  it("waits for the session of a known agent, on both tabs", () => {
    const panel = render("output", pane({ agent: "claude" }), false);
    expect(panel.text()).toBe("Waiting for the agent to report its session.");
    panel.show("flow");
    expect(panel.text()).toBe("Waiting for the agent to report its session.");
  });

  it("waits for the transcript once the session is reported", () => {
    const active = pane({ agent: "copilot", agent_session: { value: "s1" } });
    const panel = render("flow", active, false);
    expect(panel.text()).toBe("Waiting for the agent's transcript to appear.");
  });

  it("shows the same empty state on the Events tab for Claude and Copilot", () => {
    const text = "No run in this space yet.";
    for (const agent of ["claude", "copilot"]) {
      const panel = render("events", pane({ agent }), false);
      expect(panel.text()).toContain(text);
    }
  });

  it("asks for a pane when the active tab has none", () => {
    const panel = render("output", undefined, false);
    expect(panel.text()).toBe(
      `Subagent output is available for ${named} agents. Select a pane that runs one.`,
    );
  });

  it("drops a picked run when a run of the repository starts after it", () => {
    const run = (id: string, ts: string): DeliverCard => {
      const status = parseStatus({
        v: 1,
        run: id,
        status: "running",
        tasks: [],
        finished: {},
        attentions: [],
        needsYou: false,
        links: [],
        updated: new Date().toISOString(),
        tone: "neutral",
        host: { "poimen.terminal": "w1:p1" },
        events: [{ type: "run.started", tone: "neutral", ts }],
      });
      if (typeof status === "string") throw new Error(status);
      return { root: "/repo", run: id, state: { kind: "ok", status } };
    };
    const cards = signal([
      run("a", "2026-11-07T10:00:00.000Z"),
      run("b", "2026-11-07T11:00:00.000Z"),
    ]);
    const panel = render("events", pane({ cwd: "/repo" }), false, cards);
    const root = panel.fixture.nativeElement as HTMLElement;
    const select = () => root.querySelector<HTMLSelectElement>("select[aria-label=Run]")!;
    const shown = () => select().selectedOptions[0]?.textContent ?? "";
    panel.fixture.detectChanges();
    // Newest first, and the newest run is shown.
    expect(select().options.length).toBe(2);
    select().selectedIndex = 1;
    select().dispatchEvent(new Event("change"));
    panel.fixture.detectChanges();
    const picked = shown();
    // The older run stays shown after the pick.
    expect(select().selectedIndex).toBe(1);
    expect(picked).not.toBe(select().options[0]!.textContent);
    cards.update((c) => [...c, run("c", "2026-11-07T12:00:00.000Z")]);
    panel.fixture.detectChanges();
    panel.fixture.detectChanges();
    expect(select().options.length).toBe(3);
    expect(select().selectedIndex).toBe(0);
    expect(shown()).not.toBe(picked);
  });

  it("shows skipped tasks as one row that opens to the list and stays open", () => {
    const ev = (type: string, task: string, extra: Record<string, unknown> = {}) => ({
      type,
      tone: "neutral",
      ts: "2026-11-07T10:00:00.000Z",
      task,
      ...extra,
    });
    const status = parseStatus({
      v: 1,
      run: "a",
      status: "running",
      tasks: [],
      finished: {},
      attentions: [],
      needsYou: false,
      links: [],
      updated: new Date().toISOString(),
      tone: "neutral",
      host: { "poimen.terminal": "w1:p1" },
      events: [
        ev("task.started", "t1", { subject: "PBI one", text: "waits" }),
        ev("task.finished", "t1", {
          outcome: "skipped",
          reason: "blocked",
          text: "Blocked by #12",
        }),
        ev("task.started", "t2", { subject: "PBI two" }),
        ev("task.finished", "t2", { outcome: "skipped", reason: "blocked" }),
      ],
    });
    if (typeof status === "string") throw new Error(status);
    const cards = signal<DeliverCard[]>([
      { root: "/repo", run: "a", state: { kind: "ok", status } },
    ]);
    const panel = render("events", pane({ cwd: "/repo" }), false, cards);
    const root = panel.fixture.nativeElement as HTMLElement;
    panel.fixture.detectChanges();
    expect(root.querySelectorAll("[data-testid=skipped-fold]").length).toBe(1);
    expect(root.querySelector("[data-testid=skipped-fold]")!.textContent).toContain(
      "2 skipped (Blocked by #12, blocked)",
    );
    expect(root.querySelectorAll("[data-testid=skipped-task]").length).toBe(0);
    root.querySelector<HTMLButtonElement>(".fold-toggle")!.click();
    panel.fixture.detectChanges();
    const tasks = root.querySelectorAll("[data-testid=skipped-task]");
    expect(tasks.length).toBe(2);
    expect(tasks[0]!.textContent).toContain("PBI one: waits");
    // `text ?? reason` (#622): the sentence when present, else the code.
    expect(tasks[0]!.textContent).toContain("Blocked by #12");
    expect(tasks[1]!.textContent).toContain("blocked");
    // A new event keeps the fold open.
    cards.update((c) => [...c]);
    panel.fixture.detectChanges();
    expect(root.querySelectorAll("[data-testid=skipped-task]").length).toBe(2);
  });

  it("lists the events of all runs of a subject with a separator per run", () => {
    const run = (id: string, ts: string): DeliverCard => {
      const status = parseStatus({
        v: 1,
        run: id,
        status: "running",
        tasks: [],
        finished: {},
        attentions: [],
        needsYou: false,
        links: [],
        updated: new Date().toISOString(),
        tone: "neutral",
        host: {},
        subject: { kind: "github.milestone", id: "7", title: "M007" },
        events: [
          { type: "run.started", tone: "neutral", ts },
          {
            type: "step.finished",
            tone: "info",
            task: "t1",
            step: "implement",
            ts,
            link: "https://x/pr/1",
          },
        ],
      });
      if (typeof status === "string") throw new Error(status);
      return { root: "/repo", run: id, state: { kind: "ok", status } };
    };
    const cards = signal([
      run("a", "2026-11-07T10:00:00.000Z"),
      run("b", "2026-11-07T11:00:00.000Z"),
    ]);
    const panel = render("events", pane({ cwd: "/repo" }), false, cards);
    const root = panel.fixture.nativeElement as HTMLElement;
    panel.fixture.detectChanges();
    // The default stays a single run.
    expect(root.querySelectorAll("[data-testid=run-separator]").length).toBe(0);
    const select = root.querySelector<HTMLSelectElement>("select[aria-label=Run]")!;
    expect(select.querySelectorAll("optgroup").length).toBe(1);
    expect(select.options[0]!.textContent).toContain("All runs (2)");
    select.selectedIndex = 0;
    select.dispatchEvent(new Event("change"));
    panel.fixture.detectChanges();
    expect(root.querySelectorAll("[data-testid=run-separator]").length).toBe(2);
    expect(root.querySelectorAll("a.pr").length).toBe(2);
    // Back to one run.
    select.selectedIndex = 1;
    select.dispatchEvent(new Event("change"));
    panel.fixture.detectChanges();
    expect(root.querySelectorAll("[data-testid=run-separator]").length).toBe(0);
  });
});
