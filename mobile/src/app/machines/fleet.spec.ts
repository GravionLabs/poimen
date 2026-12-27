// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Bridge, MachineData } from "../bridge";
import { Fleet } from "./fleet";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

const spaces = (name: string): MachineData => ({
  machineId: "studio",
  kind: "answer",
  method: "space.list",
  result: { spaces: [{ id: "s1", name }], tabs: [] },
});

function setup() {
  const listeners = new Set<(data: MachineData) => void>();
  const bridge = {
    onMachineData: vi.fn((received: (data: MachineData) => void) => {
      listeners.add(received);
      return Promise.resolve(() => void listeners.delete(received));
    }),
    machineData: vi.fn(() => Promise.resolve([spaces("api")])),
  };
  TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: bridge }] });
  const fleet = TestBed.inject(Fleet);
  const send = (data: MachineData) => listeners.forEach((received) => received(data));
  const names = () =>
    fleet
      .snapshots()
      .get("studio")
      ?.spaces?.map((s) => s.name);
  return { fleet, bridge, listeners, send, names };
}

describe("Fleet", () => {
  it("listens once, reads what was sent before and follows what comes", async () => {
    const { fleet, bridge, listeners, send, names } = setup();
    await fleet.start();
    await fleet.start();
    expect(bridge.onMachineData).toHaveBeenCalledTimes(1);
    expect(listeners.size).toBe(1);
    expect(names()).toEqual(["api"]);
    send(spaces("web"));
    expect(names()).toEqual(["web"]);
    expect(fleet.startError()).toBeNull();
  });

  it("removes the listener and says why when the first read fails", async () => {
    const { fleet, bridge, listeners } = setup();
    bridge.machineData.mockRejectedValueOnce(new Error("no core"));
    await expect(fleet.start()).resolves.toBeUndefined();
    expect(listeners.size).toBe(0);
    expect(fleet.startError()).toBe("Error: no core");
  });

  it("listens and reads again after a failed first read", async () => {
    const { fleet, bridge, listeners, send, names } = setup();
    bridge.machineData.mockRejectedValueOnce(new Error("no core"));
    await fleet.start();
    await fleet.start();
    expect(listeners.size).toBe(1);
    expect(names()).toEqual(["api"]);
    expect(fleet.startError()).toBeNull();
    send(spaces("web"));
    expect(names()).toEqual(["web"]);
  });

  it("starts again after the listener could not be registered", async () => {
    const { fleet, bridge, names } = setup();
    bridge.onMachineData.mockRejectedValueOnce(new Error("not allowed"));
    await expect(fleet.start()).resolves.toBeUndefined();
    expect(fleet.startError()).toBe("Error: not allowed");
    expect(bridge.machineData).not.toHaveBeenCalled();
    await fleet.start();
    expect(names()).toEqual(["api"]);
    expect(fleet.startError()).toBeNull();
  });
});
