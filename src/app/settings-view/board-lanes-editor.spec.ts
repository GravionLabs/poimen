// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_BOARD_LANES, type BoardLane } from "../core/board-lanes";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { SpaceBoardMove } from "../core/space-board-move";
import { spaceCards, type SpaceCard } from "../core/space-board";
import { boardNode } from "../core/space-board.fixtures";
import { tauri } from "../core/tauri.mock";
import { BoardLanesEditor } from "./board-lanes-editor";
import { overrideEditors } from "./settings-editors.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => {
  TestBed.resetTestingModule();
  document.body.replaceChildren();
});

const NODES = [
  boardNode("a", { status: "todo" }),
  boardNode("b", { status: "todo" }),
  boardNode("c", { status: "done" }),
  boardNode("r", { status: "todo", machine: "box" }),
];

async function setup(lanes: BoardLane[] = [...DEFAULT_BOARD_LANES], offline = ["box::r"]) {
  tauri.reset();
  tauri.answer("set_board_lanes", () => null);
  const moves: { card: string; lane: string }[] = [];
  const move = {
    cards: signal<SpaceCard[]>(spaceCards(NODES)),
    blockedReason: (c: SpaceCard) => (offline.includes(c.spaceId) ? "offline" : null),
    move: vi.fn(async (c: SpaceCard, lane: string) => {
      moves.push({ card: c.spaceId, lane });
      return true;
    }),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [{ provide: SpaceBoardMove, useValue: move }],
  });
  overrideEditors();
  TestBed.inject(SettingsStore)["_settings"].set({
    ...DEFAULT_SETTINGS,
    boardLanes: lanes,
  });
  const fixture = TestBed.createComponent(BoardLanesEditor);
  document.body.append(fixture.nativeElement);
  const host = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 6; i++) {
      fixture.detectChanges();
      await new Promise<void>((r) => queueMicrotask(r));
      await fixture.whenStable();
    }
  };
  const button = (label: string) =>
    [...host.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === label || b.getAttribute("aria-label") === label,
    )!;
  const input = (name: string) => host.querySelector<HTMLInputElement>(`[name="${name}"]`)!;
  await settle();
  return { fixture, host, settle, button, input, move, moves };
}

const written = () => (tauri.calls("set_board_lanes").at(-1) as { lanes: BoardLane[] }).lanes;

describe("BoardLanesEditor", () => {
  it("renames a lane and writes only the name, the id stays", async () => {
    const { input, settle } = await setup();
    const name = input("name-todo");
    name.value = "Backlog";
    name.dispatchEvent(new Event("change"));
    await settle();
    expect(written().map((l) => l.id)).toEqual(["todo", "in-progress", "in-review", "done"]);
    expect(written()[0]).toEqual({ id: "todo", name: "Backlog" });
  });

  it("recolors a lane", async () => {
    const { input, settle } = await setup();
    const color = input("color-done");
    color.value = "#336699";
    color.dispatchEvent(new Event("change"));
    await settle();
    expect(written()[3]).toEqual({
      id: "done",
      name: "Done",
      color: "#336699",
    });
  });

  it("reorders lanes without touching the entries", async () => {
    const { button, settle } = await setup();
    button("Move Done up").click();
    await settle();
    expect(written().map((l) => l.id)).toEqual(["todo", "in-progress", "done", "in-review"]);
  });

  it("adds a lane with a new slug id", async () => {
    const { input, button, fixture, settle } = await setup();
    const field = input("lane-new");
    field.value = "In Review";
    field.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    button("Add lane").click();
    await settle();
    expect(written().at(-1)).toEqual({ id: "in-review-2", name: "In Review" });
  });

  it("sets the start flag", async () => {
    const { input, settle } = await setup();
    const start = input("start-done");
    start.checked = true;
    start.dispatchEvent(new Event("change"));
    await settle();
    expect(
      written()
        .filter((l) => l.start)
        .map((l) => l.id),
    ).toEqual(["done"]);
  });

  it("removes a lane after the dialog: moves the reachable spaces first, then writes the list", async () => {
    const { host, button, settle, move, moves } = await setup();
    button("Remove Todo").click();
    await settle();
    expect(host.querySelector("app-dialog-shell")).not.toBeNull();
    expect(host.textContent).toContain("Move 2 spaces to In progress");
    expect(host.textContent).toContain("1 on a machine that is not reachable");
    expect(tauri.calls("set_board_lanes")).toHaveLength(0);
    host.querySelector<HTMLButtonElement>("button.confirm")!.click();
    await settle();
    expect(moves).toEqual([
      { card: "a", lane: "in-progress" },
      { card: "b", lane: "in-progress" },
    ]);
    expect(move.move).toHaveBeenCalledTimes(2);
    expect(written().map((l) => l.id)).toEqual(["in-progress", "in-review", "done"]);
    expect(host.querySelector("app-dialog-shell")).toBeNull();
  });

  it("keeps the lane when a move fails", async () => {
    const { host, button, settle, move } = await setup();
    move.move.mockResolvedValueOnce(false);
    button("Remove Todo").click();
    await settle();
    host.querySelector<HTMLButtonElement>("button.confirm")!.click();
    await settle();
    expect(tauri.calls("set_board_lanes")).toHaveLength(0);
    expect(host.textContent).toContain("was not removed");
  });

  it("cancel writes nothing, and the last lane cannot be removed", async () => {
    const { host, button, settle } = await setup();
    button("Remove Todo").click();
    await settle();
    host.querySelector<HTMLButtonElement>("button.cancel")!.click();
    await settle();
    expect(tauri.calls("set_board_lanes")).toHaveLength(0);
    const one = await setup([{ id: "only", name: "Only" }]);
    expect(one.button("Remove Only").disabled).toBe(true);
  });

  it("keeps the name of an unsaved lane when the page is left", async () => {
    const { input, fixture } = await setup();
    const name = input("lane-new");
    name.value = "Blocked";
    name.dispatchEvent(new Event("input"));
    fixture.destroy();
    const back = TestBed.createComponent(BoardLanesEditor);
    back.detectChanges();
    const page = back.nativeElement as HTMLElement;
    expect(page.querySelector<HTMLInputElement>('[name="lane-new"]')!.value).toBe("Blocked");
  });
});
