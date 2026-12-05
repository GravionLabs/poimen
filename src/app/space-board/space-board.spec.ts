// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_BOARD_LANES, parseBoardLanes, type BoardLane } from "../core/board-lanes";
import { Machines } from "../core/machines";
import { RemoteSpaces } from "../core/remote-spaces";
import { SettingsStore } from "../core/settings";
import { SpaceActions } from "../core/space-actions";
import { boardNode } from "../core/space-board.fixtures";
import type { SpaceNode } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { ContextMenu } from "../ui/context-menu/context-menu";
import { SpaceBoard } from "./space-board";

describe("SpaceBoard", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  const setup = (
    initial: SpaceNode[],
    options: { lanes?: BoardLane[]; blocked?: Record<string, string> } = {},
  ) => {
    TestBed.resetTestingModule();
    const nodes = signal(initial);
    const invoke = vi.fn().mockResolvedValue(undefined);
    TestBed.configureTestingModule({
      providers: [
        { provide: TauriBridge, useValue: { invoke } },
        {
          provide: SpacesStore,
          useValue: { allSpaces: nodes, refresh: () => Promise.resolve(), appVersion: () => "1.0" },
        },
        {
          provide: Machines,
          useValue: {
            machines: () => [{ name: "box" }],
            blockedReason: (id: string) => options.blocked?.[id] ?? null,
          },
        },
        { provide: RemoteSpaces, useValue: { refresh: () => Promise.resolve() } },
        {
          provide: SettingsStore,
          useValue: { settings: () => ({ boardLanes: options.lanes ?? DEFAULT_BOARD_LANES }) },
        },
        { provide: SpaceActions, useValue: { fail: vi.fn() } },
      ],
    });
    TestBed.overrideComponent(SpaceBoard, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/space-board/space-board.html", "utf8"),
      },
    });
    TestBed.overrideComponent(ContextMenu, {
      set: {
        templateUrl: undefined,
        template: readFileSync("src/app/ui/context-menu/context-menu.html", "utf8"),
      },
    });
    const fixture = TestBed.createComponent(SpaceBoard);
    const el = fixture.nativeElement as HTMLElement;
    document.body.append(el);
    const lane = (id: string) =>
      el.querySelector<HTMLElement>(`[aria-labelledby="board-lane-${id}"]`)!;
    const titles = (id: string) =>
      [...lane(id).querySelectorAll(".card-title")].map((n) => n.textContent?.trim());
    const card = (name: string) =>
      [...el.querySelectorAll<HTMLElement>(".card")].find(
        (c) => c.querySelector(".card-title")?.textContent?.trim() === name,
      )!;
    const fire = (target: Element, type: string, init: EventInit = {}) =>
      target.dispatchEvent(new Event(type, { bubbles: true, cancelable: true, ...init }));
    return { fixture, el, nodes, invoke, lane, titles, card, fire };
  };

  it("shows a lane per configured lane; no status or an unknown lane id is in the first lane", async () => {
    const { fixture, titles, el } = setup([
      boardNode("a"),
      boardNode("b", { status: "gone" }),
      boardNode("c", { status: "in-review" }),
    ]);
    await fixture.whenStable();
    expect([...el.querySelectorAll(".lane-title")].map((n) => n.textContent)).toEqual([
      "Todo",
      "In progress",
      "In review",
      "Done",
    ]);
    expect(titles("todo")).toEqual(["a", "b"]);
    expect(titles("in-review")).toEqual(["c"]);
  });

  it("uses the lanes of the user config", async () => {
    const lanes = parseBoardLanes([
      { id: "next", name: "Next" },
      { id: "later", name: "Later" },
    ]);
    const { fixture, el } = setup([boardNode("a", { status: "later" })], { lanes });
    await fixture.whenStable();
    expect(el.querySelectorAll(".lane").length).toBe(2);
    expect(el.querySelector('[aria-labelledby="board-lane-later"] .card-title')?.textContent).toBe(
      "a",
    );
  });

  it("shows repository, branch, machine and the agents apart from the space status", async () => {
    const { fixture, card } = setup([
      boardNode("api", { status: "todo", branch: "feat/x", agents: ["working", "blocked"] }),
      boardNode("remote", { machine: "box" }),
    ]);
    await fixture.whenStable();
    const api = card("api");
    expect(api.querySelector(".card-foot")?.textContent).toContain("poimen");
    expect(api.querySelector(".card-foot")?.textContent).toContain("feat/x");
    expect(api.querySelector(".foot-machine")?.textContent).toBe("This Mac");
    const agents = [...api.querySelectorAll(".agents .agent")].map((a) => a.textContent?.trim());
    expect(agents).toEqual([
      expect.stringContaining("working"),
      expect.stringContaining("blocked"),
    ]);
    expect(card("remote").querySelector(".foot-machine")?.textContent).toBe("box");
  });

  it("moves a card by drag and writes only space.set_status", async () => {
    const { fixture, card, lane, fire, invoke } = setup([boardNode("a", { status: "todo" })]);
    await fixture.whenStable();
    fire(card("a"), "dragstart");
    fire(lane("done"), "dragover");
    fire(lane("done"), "drop");
    await fixture.whenStable();
    expect(invoke.mock.calls.map((c) => c[0])).toEqual(["space_set_status"]);
    expect(invoke).toHaveBeenCalledWith("space_set_status", { spaceId: "a", status: "done" });
  });

  it("ranks a drop on a card before it", async () => {
    const { fixture, card, fire, invoke } = setup([
      boardNode("a", { status: "todo", status_order: 1 }),
      boardNode("b", { status: "done", status_order: 1 }),
    ]);
    await fixture.whenStable();
    fire(card("a"), "dragstart");
    fire(card("b"), "drop");
    await fixture.whenStable();
    expect(invoke).toHaveBeenCalledWith("space_set_status", {
      spaceId: "a",
      status: "done",
      before: "b",
    });
  });

  it("moves with Alt+Arrow to the next lane and writes the same request", async () => {
    const { fixture, card, invoke } = setup([boardNode("a", { status: "todo" })]);
    await fixture.whenStable();
    card("a").dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", altKey: true, bubbles: true }),
    );
    await fixture.whenStable();
    expect(invoke).toHaveBeenCalledWith("space_set_status", {
      spaceId: "a",
      status: "in-progress",
    });
    await fixture.whenStable();
    expect(document.activeElement).toBe(card("a"));
  });

  it("opens the card menu with a Move to… entry per lane and moves on a pick", async () => {
    const { fixture, card, fire, invoke } = setup([boardNode("a", { status: "todo" })]);
    await fixture.whenStable();
    fire(card("a"), "contextmenu");
    fixture.detectChanges();
    await fixture.whenStable();
    const items = [
      ...document.querySelectorAll<HTMLElement>('[role="menuitemradio"], [role="menuitem"]'),
    ];
    expect(items.map((i) => i.textContent?.replace("✓", "").trim())).toEqual(
      expect.arrayContaining(["Todo", "In progress", "In review", "Done"]),
    );
    items.find((i) => i.textContent?.includes("In review"))!.click();
    await fixture.whenStable();
    expect(invoke).toHaveBeenCalledWith("space_set_status", { spaceId: "a", status: "in-review" });
  });

  it("keeps every lane while a filter is active and shows the dragged card until the drag ends", async () => {
    const { fixture, el, card, lane, titles, fire } = setup([
      boardNode("api", { status: "todo" }),
      boardNode("web", { status: "done" }),
    ]);
    await fixture.whenStable();
    const input = el.querySelector<HTMLInputElement>("input")!;
    input.value = "web";
    fire(input, "input");
    fixture.detectChanges();
    expect(el.querySelectorAll(".lane").length).toBe(4);
    expect(titles("todo")).toEqual([]);
    expect(titles("done")).toEqual(["web"]);

    input.value = "api";
    fire(input, "input");
    fixture.detectChanges();
    fire(card("api"), "dragstart");
    input.value = "web";
    fire(input, "input");
    fixture.detectChanges();
    expect(titles("todo")).toEqual(["api"]);
    fire(card("api"), "dragend");
    fixture.detectChanges();
    expect(titles("todo")).toEqual([]);
    expect(lane("done")).toBeTruthy();
  });

  it("makes a machine without set_status read-only after the first refusal", async () => {
    const { fixture, card, lane, fire, invoke } = setup([
      boardNode("r", { machine: "box", status: "done" }),
    ]);
    invoke.mockRejectedValueOnce("unknown_method");
    await fixture.whenStable();
    fire(card("r"), "dragstart");
    fire(lane("in-review"), "drop");
    await fixture.whenStable();
    fixture.detectChanges();
    expect(card("r").getAttribute("draggable")).toBe("false");
    expect(card("r").classList.contains("locked")).toBe(true);
    expect(card("r").querySelector(".card-reason")?.textContent?.trim()).toBeTruthy();
    expect(lane("todo").contains(card("r"))).toBe(true);
    invoke.mockClear();
    fire(card("r"), "dragstart");
    fire(lane("done"), "drop");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("dims the cards of an offline machine and does not drag them", async () => {
    const { fixture, card, lane, fire, invoke } = setup(
      [boardNode("r", { machine: "box", status: "todo" })],
      { blocked: { "box::r": "box is offline" } },
    );
    await fixture.whenStable();
    expect(card("r").classList.contains("offline")).toBe(true);
    expect(card("r").getAttribute("draggable")).toBe("false");
    fire(card("r"), "dragstart");
    fire(lane("done"), "drop");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("offers Move to <lane>? for a pull request that matches a lane hint, and moves on a click only", async () => {
    const lanes = parseBoardLanes([
      { id: "todo", name: "Todo" },
      { id: "review", name: "Review", suggest: "pr_open" },
    ]);
    const node = boardNode("a", { status: "todo", branch: "x" });
    node.rows = [
      {
        pane: { terminal_id: "t", space_id: "a", agent_status: "idle" } as never,
        tab: "t",
        name: "t",
        worktree: false,
        pr: {
          number: 7,
          title: "t",
          url: "u",
          state: "open",
          isDraft: false,
          checks: { state: "none" },
        } as never,
      },
    ];
    const { fixture, card, invoke } = setup([node], { lanes });
    await fixture.whenStable();
    expect(invoke).not.toHaveBeenCalled();
    const suggest = [...card("a").querySelectorAll("button")].find((b) =>
      b.textContent?.includes("Move to Review?"),
    )!;
    suggest.click();
    await fixture.whenStable();
    expect(invoke).toHaveBeenCalledWith("space_set_status", { spaceId: "a", status: "review" });
  });
});
