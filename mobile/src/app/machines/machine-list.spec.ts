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
    expect(statusLabel({ state: "waiting", error: "x", retryInMs: 1500 })).toBe(
      "Offline · retry in 2 s",
    );
  });

  it("shows each machine with its state and why an offline one is offline", () => {
    const fixture = TestBed.createComponent(MachineList);
    fixture.componentRef.setInput("machines", [
      machine("studio", { state: "connected", version: "0.68.3" }),
      machine("laptop", {
        state: "waiting",
        error: "the relay refused: unknown machine",
        retryInMs: 4000,
      }),
    ]);
    fixture.detectChanges();
    const rows = [...(fixture.nativeElement as HTMLElement).querySelectorAll(".machine")];
    expect(rows.map((r) => r.querySelector(".name")?.textContent)).toEqual(["studio", "laptop"]);
    expect(rows[0].textContent).toContain("Connected · poimen 0.68.3");
    expect(rows[0].querySelector(".detail")).toBeNull();
    expect(rows[1].querySelector(".detail")?.textContent).toBe(
      "the relay refused: unknown machine",
    );
  });
});
