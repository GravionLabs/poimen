// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Bridge, Machine, MachineData } from "../bridge";
import { AgentDrafts } from "./agent-drafts";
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

  it("drops all of a machine that left the list and takes no late data of it", async () => {
    const { fleet, send, names } = setup();
    const drafts = TestBed.inject(AgentDrafts);
    const listed = (machineId: string): Machine => ({
      machineId,
      name: machineId,
      relayUrl: "wss://relay.example",
      lastSeen: null,
      status: { state: "waiting", error: "x", retryInMs: 1000 },
      retryAt: null,
      connection: 1,
    });
    await fleet.start();
    fleet.connections([listed("studio"), listed("laptop")]);
    drafts.of("studio", "t1").text.set("unsent");
    drafts.of("laptop", "t1").text.set("kept");
    fleet.refuseApprovals("studio");
    send({ ...spaces("web"), machineId: "laptop" });

    fleet.connections([listed("laptop")]);
    send(spaces("late"));

    expect(fleet.snapshots().has("studio")).toBe(false);
    expect(fleet.approvalsOff("studio")).toBe(false);
    expect(drafts.of("studio", "t1").text()).toBe("");
    // A machine that only went away keeps what is known of it.
    expect(fleet.snapshots().get("laptop")?.spaces).toHaveLength(1);
    expect(drafts.of("laptop", "t1").text()).toBe("kept");
    expect(names()).toBeUndefined();
  });

  it("reads a machine paired again from the core, then follows it", async () => {
    const { fleet, bridge, send, names } = setup();
    const studio: Machine = {
      machineId: "studio",
      name: "studio",
      relayUrl: "wss://relay.example",
      lastSeen: null,
      status: { state: "connecting" },
      retryAt: null,
      connection: 0,
    };
    await fleet.start();
    fleet.connections([studio]);
    fleet.connections([]);
    // Data of the new pairing that came before the list naming the machine is in the core.
    send(spaces("early"));
    bridge.machineData.mockResolvedValueOnce([spaces("new")]);
    fleet.connections([studio]);
    await vi.waitFor(() => expect(names()).toEqual(["new"]));
    send(spaces("web"));
    expect(names()).toEqual(["web"]);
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
