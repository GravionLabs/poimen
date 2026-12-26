// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { ConnectionLineBuilder, EFConnectableSide, FCanvasComponent } from "@foblex/flow";
import { HxFlow } from "@gravionlabs/helix-flow";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { MAIN_NODE_ID } from "../core/flow-graph";
import { SpacesStore } from "../core/spaces-store";
import { TokenTotalsService } from "../core/token-totals";
import { Subagents, type MainCall } from "../core/transcripts";
import { UiState } from "../core/ui-state";
import { FlowView } from "./flow-view";
import { FLOW_MIN_SCALE } from "./flow-keep-view";

const skill = (id: string): MainCall => ({
  tool_use_id: id,
  name: "Skill",
  target: id,
  detail: "",
  started: "2026-11-02T04:00:01Z",
  ended: "2026-11-02T04:00:02Z",
  is_error: false,
});

const agent = (id: string) => ({
  agent_id: id,
  agent_type: "general-purpose",
  description: `Agent ${id}`,
  tool_use_id: `t-${id}`,
  spawn_depth: 1,
  worktree_branch: null,
  status: "running",
  started: "2026-11-02T04:00:10Z",
  last: "2026-11-02T04:00:20Z",
});

describe("FlowView on hx-flow", () => {
  const size = ["clientWidth", "clientHeight"] as const;
  const original = size.map((name) => Object.getOwnPropertyDescriptor(Element.prototype, name)!);

  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
    // jsdom has no layout: it observes no sizes, and without a size `hx-flow` never fits.
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe(): void {}
        unobserve(): void {}
        disconnect(): void {}
      },
    );
    Object.defineProperty(Element.prototype, "clientWidth", { configurable: true, get: () => 800 });
    Object.defineProperty(Element.prototype, "clientHeight", {
      configurable: true,
      get: () => 400,
    });
  });
  afterAll(() => {
    vi.unstubAllGlobals();
    size.forEach((name, i) => Object.defineProperty(Element.prototype, name, original[i]!));
  });

  const calls = signal<MainCall[]>([]);
  const agents = signal<ReturnType<typeof agent>[]>([]);
  const direction = signal<"LR" | "TB">("LR");

  afterEach(() => vi.useRealTimers());

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    calls.set([skill("s1")]);
    agents.set([]);
    direction.set("LR");
  });

  async function render() {
    TestBed.resetTestingModule();
    TestBed.overrideComponent(FlowView, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/bottom-panel/flow-view.html", "utf8"),
      },
    });
    TestBed.configureTestingModule({
      providers: [
        {
          provide: Subagents,
          useValue: {
            paneId: signal(null),
            agents,
            entries: signal(new Map()),
            main: () => ({ calls: calls(), tools: 0 }),
          },
        },
        { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
        { provide: TokenTotalsService, useValue: { totals: signal(new Map()) } },
        {
          provide: UiState,
          useValue: { flowDirection: direction, setFlowDirection: direction.set.bind(direction) },
        },
      ],
    });
    const fixture = TestBed.createComponent(FlowView);
    fixture.componentInstance.now = Date.parse("2026-11-02T04:01:00Z");
    const el = fixture.nativeElement as HTMLElement;
    const settle = async () => {
      fixture.detectChanges();
      // `hx-flow` asks for its automatic fit in a timer.
      await vi.runOnlyPendingTimersAsync();
      fixture.detectChanges();
    };
    await settle();
    const debug = fixture.debugElement.query(By.directive(HxFlow));
    const flow = debug.injector.get(HxFlow);
    // What `hx-flow` does once its canvas has rendered or changed its size.
    const rendered = () => (flow as unknown as { rendered(): void }).rendered();
    rendered();
    const canvas = fixture.debugElement.query(By.directive(FCanvasComponent))
      .componentInstance as FCanvasComponent;
    const view = () => {
      const { position, scaledPosition, scale } = canvas.transform;
      return { x: position.x + scaledPosition.x, y: position.y + scaledPosition.y, scale };
    };
    /** Zooms and pans as a person would have. */
    const move = () => {
      canvas.transform.position = { x: -123, y: 45 };
      canvas.transform.scaledPosition = { x: 0, y: 0 };
      canvas.transform.scale = 0.5;
    };
    const press = (label: string) =>
      el.querySelector<HTMLButtonElement>(`.tools button[aria-label="${label}"]`)!.click();
    /** The corner of every node, by its id. */
    const places = () =>
      new Map(
        (
          flow as unknown as {
            layout(): {
              nodes: { node: { id: string }; position: { x: number; y: number } }[];
            };
          }
        )
          .layout()
          .nodes.map((n) => [n.node.id, n.position]),
      );
    /** The node that is read out with a name starting with `title`. */
    const node = (title: string) => el.querySelector<HTMLElement>(`[aria-label^="${title},"]`)!;
    return { fixture, el, settle, rendered, view, move, press, places, node };
  }

  it("fits a new view, never larger than 100 %", async () => {
    const { view } = await render();
    expect(view().scale).toBe(1);
    expect(view().x).toBeGreaterThan(0);
  });

  it("keeps zoom and position when new events add nodes", async () => {
    const { settle, rendered, view, move, node } = await render();
    move();
    calls.set([skill("s1"), skill("s2"), skill("s3")]);
    await settle();
    rendered();
    expect(node("s3")).not.toBeNull();
    expect(view()).toEqual({ x: -123, y: 45, scale: 0.5 });
  });

  it("fits again on the Fit button and after a change of direction", async () => {
    const { settle, view, move, press } = await render();
    move();
    press("Fit to view");
    expect(view().scale).toBe(1);

    // New nodes first: the fit of the new direction must still happen.
    calls.set([skill("s1"), skill("s2")]);
    await settle();
    move();
    press("Layout top to bottom");
    await settle();
    expect(direction()).toBe("TB");
    expect(view().x).not.toBe(-123);
    expect(view().scale).not.toBe(0.5);
  });

  it("zooms out no further than before", async () => {
    const { view, press } = await render();
    for (let i = 0; i < 30; i++) press("Zoom out");
    expect(view().scale).toBeCloseTo(FLOW_MIN_SCALE);
  });

  it("places nodes in call order along the direction, parallel subagents beside each other", async () => {
    calls.set([]);
    agents.set([agent("a"), agent("b")]);
    const { settle, places } = await render();
    let at = places();
    const main = () => at.get(MAIN_NODE_ID)!;
    expect(at.get("t-a")!.x).toBeGreaterThan(main().x);
    expect(at.get("t-a")!.x).toBe(at.get("t-b")!.x);
    expect(at.get("t-a")!.y).not.toBe(at.get("t-b")!.y);

    direction.set("TB");
    await settle();
    at = places();
    expect(at.get("t-a")!.y).toBeGreaterThan(main().y);
    expect(at.get("t-a")!.y).toBe(at.get("t-b")!.y);
  });

  it("keeps 56 between ranks and 24 within one, also after a change of direction", async () => {
    calls.set([]);
    agents.set([agent("a"), agent("b")]);
    const { settle, places } = await render();
    // From corner to corner: the node (220 x 100) and the gap.
    const steps = () => {
      const [main, a, b] = [MAIN_NODE_ID, "t-a", "t-b"].map((id) => places().get(id)!);
      return {
        rank: { x: a!.x - main!.x, y: a!.y - main!.y },
        beside: { x: Math.abs(b!.x - a!.x), y: Math.abs(b!.y - a!.y) },
      };
    };
    expect(steps().rank.x).toBe(220 + 56);
    expect(steps().beside).toEqual({ x: 0, y: 100 + 24 });

    direction.set("TB");
    await settle();
    expect(steps().rank.y).toBe(100 + 56);
    expect(steps().beside).toEqual({ x: 220 + 24, y: 0 });
  });

  it("draws the edges in right-angled segments with rounded corners", async () => {
    const { fixture } = await render();
    // jsdom measures no nodes, so the line builder of the canvas is asked directly.
    const canvas = fixture.debugElement.query(By.directive(FCanvasComponent));
    const { path } = canvas.injector.get(ConnectionLineBuilder).handle({
      type: "hx-flow-route",
      payload: {
        source: { x: 0, y: 0 },
        sourceSide: EFConnectableSide.RIGHT,
        target: { x: 56, y: 100 },
        targetSide: EFConnectableSide.LEFT,
        waypoints: [],
        radius: 0,
        offset: 0,
      },
    });
    expect(path).toMatch(/^M 0 0 L 20 0 Q 28 0 28 8 L 28 92 Q 28 100 36 100 L 56(\.\d+)? 100/);
  });

  it("shows a minimap inside the canvas and removes it with the view", async () => {
    const { fixture, el } = await render();
    expect(el.querySelectorAll("f-flow > f-minimap svg")).toHaveLength(1);
    const minimap = el.querySelector("f-minimap")!;
    fixture.destroy();
    expect(minimap.isConnected).toBe(false);
  });

  it("opens the subagent of a node chosen by click or key", async () => {
    calls.set([]);
    agents.set([agent("a")]);
    const { fixture, node } = await render();
    const opened = vi.fn();
    fixture.componentInstance.openAgent.subscribe(opened);
    // Running: the state `hx-flow` reads out, then the status poimen shows.
    const chosen = node("Agent a");
    expect(chosen.getAttribute("aria-label")).toBe("Agent a, agent, current, running");
    chosen.click();
    chosen.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(opened.mock.calls).toEqual([["a"], ["a"]]);
  });

  it("makes only a node that opens something a button with a tab stop", async () => {
    agents.set([agent("a")]);
    const { node } = await render();
    const semantics = (title: string) =>
      ["role", "tabindex"].map((name) => node(title).getAttribute(name));
    expect(semantics("Agent a")).toEqual(["button", "0"]);
    expect(semantics("s1")).toEqual(["group", null]);
  });

  /** A node that reaches out of the panel to the left, and the centering `hx-flow` asks for. */
  async function cutNode() {
    calls.set([]);
    agents.set([agent("a")]);
    const rendering = await render();
    const chosen = rendering.node("Agent a");
    vi.spyOn(chosen, "getBoundingClientRect").mockReturnValue(new DOMRect(-50, 0, 220, 100));
    const canvas = rendering.fixture.debugElement.query(By.directive(FCanvasComponent))
      .componentInstance as FCanvasComponent;
    const centered = vi.spyOn(canvas, "centerGroupOrNode").mockImplementation(() => undefined);
    return { ...rendering, chosen, centered };
  }

  it("keeps the position when a click focuses a node that is partly outside", async () => {
    const { chosen, centered } = await cutNode();
    chosen.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    chosen.focus();
    chosen.click();
    expect(centered).not.toHaveBeenCalled();
  });

  it("centers a node that is partly outside on keyboard focus, also after a click", async () => {
    const { chosen, centered } = await cutNode();
    chosen.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    chosen.click();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true }));
    chosen.focus();
    expect(centered).toHaveBeenCalledOnce();
  });

  it("gives the dot background the zoom and position of the canvas", async () => {
    const { fixture, el, move } = await render();
    move();
    const canvas = fixture.debugElement.query(By.directive(FCanvasComponent))
      .componentInstance as FCanvasComponent;
    canvas.redraw();
    await Promise.resolve();
    const style = el.querySelector<HTMLElement>("hx-flow")!.style;
    expect(
      ["--flow-x", "--flow-y", "--flow-scale"].map((name) => style.getPropertyValue(name)),
    ).toEqual(["-123px", "45px", "0.5"]);
  });
});
