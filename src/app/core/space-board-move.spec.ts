// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_BOARD_LANES } from "./board-lanes";
import { Machines } from "./machines";
import { RemoteSpaces } from "./remote-spaces";
import { SettingsStore } from "./settings";
import { SpaceActions } from "./space-actions";
import { SpaceBoardMove } from "./space-board-move";
import { boardNode } from "./space-board.fixtures";
import type { SpaceNode } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import { signal } from "@angular/core";

describe("SpaceBoardMove", () => {
  const nodes = signal<SpaceNode[]>([]);
  const invoke = vi.fn();
  const refresh = vi.fn();
  const refreshRemote = vi.fn();
  const fail = vi.fn();
  const blocked = new Map<string, string>();

  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  beforeEach(() => {
    TestBed.resetTestingModule();
    invoke.mockReset().mockResolvedValue(undefined);
    refresh.mockReset().mockResolvedValue(undefined);
    refreshRemote.mockReset().mockResolvedValue(undefined);
    fail.mockReset();
    blocked.clear();
    nodes.set([
      boardNode("a", { status: "todo", status_order: 1 }),
      boardNode("b", { status: "todo", status_order: 2 }),
      boardNode("r1", { machine: "box" }),
    ]);
    TestBed.configureTestingModule({
      providers: [
        { provide: TauriBridge, useValue: { invoke } },
        {
          provide: SpacesStore,
          useValue: { allSpaces: nodes, refresh, appVersion: () => "0.50.0" },
        },
        {
          provide: Machines,
          useValue: {
            machines: () => [{ name: "box" }],
            blockedReason: (id: string) => blocked.get(id) ?? null,
          },
        },
        { provide: RemoteSpaces, useValue: { refresh: refreshRemote } },
        {
          provide: SettingsStore,
          useValue: { settings: () => ({ boardLanes: DEFAULT_BOARD_LANES }) },
        },
        { provide: SpaceActions, useValue: { fail } },
      ],
    });
  });

  const card = (service: SpaceBoardMove, name: string) =>
    service.cards().find((c) => c.name === name)!;

  it("writes only space.set_status, with the lane and the neighbor of the same server", async () => {
    const service = TestBed.inject(SpaceBoardMove);
    const ok = await service.move(card(service, "a"), "done", card(service, "b"));
    expect(ok).toBe(true);
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("space_set_status", {
      spaceId: "a",
      status: "done",
      before: "b",
    });
    expect(refresh).toHaveBeenCalled();
  });

  it("sends no neighbor of another server and refreshes the machine of a remote card", async () => {
    const service = TestBed.inject(SpaceBoardMove);
    await service.move(card(service, "r1"), "done", card(service, "a"));
    expect(invoke).toHaveBeenCalledWith("space_set_status", { spaceId: "box::r1", status: "done" });
    expect(refreshRemote).toHaveBeenCalledWith("box");
  });

  it("shows the card in the new lane while the write is in flight", async () => {
    let finish!: () => void;
    invoke.mockReturnValue(new Promise<void>((resolve) => (finish = resolve)));
    const service = TestBed.inject(SpaceBoardMove);
    const a = card(service, "a");
    const moving = service.move(a, "done");
    expect(service.laneOf(a)).toBe("done");
    finish();
    await moving;
    expect(service.laneOf(a)).toBe("todo");
  });

  it("puts the card back and shows the error when the write fails", async () => {
    invoke.mockRejectedValue("server gone");
    const service = TestBed.inject(SpaceBoardMove);
    const a = card(service, "a");
    expect(await service.move(a, "done")).toBe(false);
    expect(service.laneOf(a)).toBe("todo");
    expect(service.error()).toBe("Could not move a: server gone");
    expect(fail).toHaveBeenCalledWith("Could not move a: server gone");
    expect(refresh).not.toHaveBeenCalled();
  });

  it("makes a machine read-only once its server answers unknown_method", async () => {
    invoke.mockRejectedValue("unknown_method");
    const service = TestBed.inject(SpaceBoardMove);
    const remote = card(service, "r1");
    expect(await service.move(remote, "done")).toBe(false);
    expect(service.blockedReason(remote)).toContain("too old for the board");
    expect(service.blockedReason(remote)).toContain("0.50.0");
    expect(service.laneOf(remote)).toBe("todo");
    invoke.mockClear();
    expect(await service.move(remote, "done")).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
    expect(service.blockedReason(card(service, "a"))).toBeNull();
  });

  it("does not move the card of an offline machine", async () => {
    blocked.set("box::r1", "box is offline");
    const service = TestBed.inject(SpaceBoardMove);
    expect(await service.move(card(service, "r1"), "done")).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
    expect(service.error()).toBe("box is offline");
  });

  it("moves the space of an id (the palette) and refuses an unknown lane", async () => {
    const service = TestBed.inject(SpaceBoardMove);
    expect(await service.moveSpace("nope", "done")).toBe(false);
    expect(await service.moveSpace("a", "nope")).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
    expect(await service.moveSpace("a", "in-review")).toBe(true);
    expect(invoke).toHaveBeenCalledWith("space_set_status", { spaceId: "a", status: "in-review" });
  });
});
