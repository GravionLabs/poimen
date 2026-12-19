// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { Machine } from "../bridge";
import { MachineList, statusLabel } from "./machine-list";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

const machine = (name: string, status: Machine["status"]): Machine => ({
  machineId: name,
  name,
  relayUrl: "wss://relay.example",
  lastSeen: null,
  status,
});

describe("MachineList", () => {
  it("names each connection state", () => {
    expect(statusLabel({ state: "connected", version: "0.68.3" })).toBe(
      "Connected · poimen 0.68.3",
    );
    expect(statusLabel({ state: "connecting" })).toBe("Connecting…");
    expect(statusLabel({ state: "waiting", error: "x", retryInMs: 1500 })).toBe("Unreachable");
  });

  it("marks an unreachable machine with when it was last seen and why", () => {
    const fixture = TestBed.createComponent(MachineList);
    fixture.componentRef.setInput("machines", [
      machine("studio", { state: "connected", version: "0.68.3" }),
      {
        ...machine("laptop", {
          state: "waiting",
          error: "the relay refused: unknown machine",
          retryInMs: 4000,
        }),
        lastSeen: Date.now() - 5 * 60_000,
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
});
