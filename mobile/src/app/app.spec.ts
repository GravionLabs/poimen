// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { App } from "./app";
import { Bridge, Machine } from "./bridge";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

const STUDIO: Machine = {
  machineId: "66687aad",
  name: "Machine 66687aad",
  relayUrl: "wss://relay.example",
  lastSeen: null,
  status: { state: "connected", version: "0.68.3" },
};

async function setup(list: () => Promise<Machine[]>) {
  let changed: () => void = () => undefined;
  const bridge = {
    listMachines: vi.fn(list),
    onMachinesChanged: vi.fn((callback: () => void) => {
      changed = callback;
      return Promise.resolve(() => undefined);
    }),
  };
  TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: bridge }] });
  const fixture = TestBed.createComponent(App);
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  fixture.detectChanges();
  await settle();
  return { el: fixture.nativeElement as HTMLElement, bridge, settle, changed: () => changed() };
}

describe("App", () => {
  it("names the next step when no machine is paired", async () => {
    const { el } = await setup(() => Promise.resolve([]));
    expect(el.querySelector(".empty")?.textContent).toContain("No machine is paired yet.");
    expect(el.querySelector(".pair")?.textContent).toContain("Pair with a machine");
  });

  it("lists the machines again when the core reports a change", async () => {
    const machines: Machine[] = [];
    const { el, changed, settle } = await setup(() => Promise.resolve([...machines]));
    machines.push(STUDIO);
    changed();
    await settle();
    expect(el.querySelector(".machine")?.textContent).toContain("Connected · poimen 0.68.3");
  });

  it("shows the pairing view and comes back to the list with Cancel", async () => {
    const { el, settle } = await setup(() => Promise.resolve([]));
    el.querySelector<HTMLButtonElement>(".pair")!.click();
    await settle();
    expect(el.querySelector("app-pairing-view")).not.toBeNull();
    const cancel = [...el.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === "Cancel",
    )!;
    cancel.click();
    await settle();
    expect(el.querySelector("app-pairing-view")).toBeNull();
  });

  it("offers a retry when the list cannot be read", async () => {
    let fail = true;
    const { el, settle } = await setup(() =>
      fail ? Promise.reject(new Error("no core")) : Promise.resolve([STUDIO]),
    );
    expect(el.textContent).toContain("no core");
    fail = false;
    el.querySelector<HTMLButtonElement>(".retry")!.click();
    await settle();
    expect(el.querySelector(".machine")).not.toBeNull();
  });
});
