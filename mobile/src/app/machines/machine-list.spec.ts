// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Machine } from "../bridge";
import { MachineList, statusLabel } from "./machine-list";
import { Snapshot } from "./machine-model";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => {
  TestBed.resetTestingModule();
  vi.useRealTimers();
});

const machine = (name: string, status: Machine["status"]): Machine => ({
  machineId: name,
  name,
  relayUrl: "wss://relay.example",
  lastSeen: null,
  status,
  retryAt: null,
  connection: 1,
});

describe("MachineList", () => {
  it("names each connection state", () => {
    expect(statusLabel({ state: "connected", version: "0.68.3" })).toBe(
      "Connected · poimen 0.68.3",
    );
    expect(statusLabel({ state: "connecting" })).toBe("Connecting…");
    expect(statusLabel({ state: "waiting", error: "x", retryInMs: 1500 })).toBe("Unreachable");
    expect(statusLabel({ state: "pairAgain" })).toBe("Pair again");
    expect(statusLabel({ state: "notAccepted" })).toBe("This machine no longer accepts this phone");
  });

  it("offers Remove for a machine in every state", () => {
    const states: Machine["status"][] = [
      { state: "connected", version: "0.68.3" },
      { state: "connecting" },
      { state: "waiting", error: "x", retryInMs: 1000 },
      { state: "pairAgain" },
      { state: "notAccepted" },
    ];
    const fixture = TestBed.createComponent(MachineList);
    const asked: string[] = [];
    fixture.componentInstance.remove.subscribe((m) => asked.push(m.machineId));
    fixture.componentRef.setInput(
      "machines",
      states.map((status) => machine(status.state, status)),
    );
    fixture.detectChanges();
    const rows = [...(fixture.nativeElement as HTMLElement).querySelectorAll(".machine")];
    for (const row of rows) row.querySelector<HTMLButtonElement>(".head .remove")!.click();
    expect(asked).toEqual(states.map((s) => s.state));
    expect(rows[4].querySelector(".head")?.textContent).toContain(
      "This machine no longer accepts this phone",
    );
  });

  it("asks to pair again with a machine whose device key is lost", () => {
    const fixture = TestBed.createComponent(MachineList);
    fixture.componentRef.setInput("machines", [machine("studio", { state: "pairAgain" })]);
    fixture.detectChanges();
    const row = (fixture.nativeElement as HTMLElement).querySelector(".machine")!;
    expect(row.querySelector("hx-tag")?.textContent).toContain("Pair again");
    expect(row.querySelector(".pair-again")?.textContent).toContain("Pair with the machine again.");
    // No connection runs: no spaces, and no endless loading.
    expect(row.querySelector("app-machine-spaces")).toBeNull();
  });

  it("marks an unreachable machine with when it was last seen and why", () => {
    vi.useFakeTimers({ toFake: ["Date"], now: 1_000_000_000 });
    const fixture = TestBed.createComponent(MachineList);
    fixture.componentRef.setInput("machines", [
      machine("studio", { state: "connected", version: "0.68.3" }),
      {
        ...machine("laptop", {
          state: "waiting",
          error: "the relay refused: unknown machine",
          retryInMs: 4000,
        }),
        lastSeen: 1_000_000_000 - 5 * 60_000,
        retryAt: 1_000_004_000,
      },
      machine("old", {
        state: "waiting",
        error: "the relay refused: unknown machine",
        retryInMs: 4000,
      }),
    ]);
    fixture.detectChanges();
    const rows = [...(fixture.nativeElement as HTMLElement).querySelectorAll(".machine")];
    expect(rows.map((r) => r.querySelector(".name")?.textContent)).toEqual([
      "studio",
      "laptop",
      "old",
    ]);
    expect(rows[0].textContent).toContain("Connected · poimen 0.68.3");
    expect(rows[0].querySelector(".detail")).toBeNull();
    expect(rows[1].querySelector("hx-tag")?.textContent).toContain("Unreachable");
    expect(rows[1].querySelector(".seen")?.textContent?.trim()).toBe(
      "Last seen 5 min ago · retry in 4 s",
    );
    expect(rows[1].querySelector(".error")?.textContent).toBe("the relay refused: unknown machine");
    expect(rows[2].querySelector(".seen")?.textContent).toContain("Never reached");
    // Nothing known of it: no spaces, and no endless loading.
    expect(rows[2].querySelector("app-machine-spaces")).toBeNull();
  });

  it("counts down to the next attempt each second, also when the list is read again", () => {
    vi.useFakeTimers({
      toFake: ["Date", "setInterval", "clearInterval"],
      now: 1_000_000_000,
    });
    const fixture = TestBed.createComponent(MachineList);
    const waiting = (): Machine => ({
      ...machine("studio", { state: "waiting", error: "x", retryInMs: 3000 }),
      retryAt: 1_000_003_000,
    });
    const show = (machines: Machine[]) => {
      fixture.componentRef.setInput("machines", machines);
      fixture.detectChanges();
    };
    const seen = () =>
      (fixture.nativeElement as HTMLElement).querySelector(".seen")?.textContent?.trim();
    const second = () => {
      vi.advanceTimersByTime(1000);
      fixture.detectChanges();
    };
    show([waiting()]);
    expect(seen()).toBe("Never reached · retry in 3 s");
    second();
    expect(seen()).toBe("Never reached · retry in 2 s");
    // Another machine changed: the core lists all of them again.
    show([waiting(), machine("laptop", { state: "connecting" })]);
    expect(seen()).toBe("Never reached · retry in 2 s");
    second();
    expect(seen()).toBe("Never reached · retry in 1 s");
    second();
    expect(seen()).toBe("Never reached · connecting…");

    show([machine("studio", { state: "connected", version: "0.68.3" })]);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("marks the last known spaces as stale while the machine is redialed, not once connected", () => {
    const fixture = TestBed.createComponent(MachineList);
    const known: Snapshot = { spaces: [{ id: "s1", name: "api" }], terminals: [] };
    fixture.componentRef.setInput("snapshots", new Map([["studio", known]]));
    const stale = () =>
      (fixture.nativeElement as HTMLElement).querySelector(".machine .stale")?.textContent;

    fixture.componentRef.setInput("machines", [machine("studio", { state: "connecting" })]);
    fixture.detectChanges();
    expect(stale()).toBe("Its state when it was last seen:");
    expect(
      (fixture.nativeElement as HTMLElement).querySelector("app-machine-spaces")?.textContent,
    ).toContain("api");

    fixture.componentRef.setInput("machines", [
      machine("studio", { state: "connected", version: "0.68.3" }),
    ]);
    fixture.detectChanges();
    expect(stale()).toBeUndefined();
  });
});
