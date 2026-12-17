// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SettingsStore } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { Deliver } from "./deliver";
import { DeliverView } from "./deliver-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

/** The Runs view with one milestone group, after the settings and the lookup answered. */
async function render(deliverEnabled: boolean | null, found: boolean) {
  tauri.reset();
  tauri.answer("get_settings", () => ({ deliverEnabled }));
  tauri.answer("deliver_available", () => found);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
  TestBed.overrideComponent(DeliverView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/deliver/deliver-view.html", "utf8"),
    },
  });
  await TestBed.inject(SettingsStore).start();
  const fixture = TestBed.createComponent(DeliverView);
  const el = fixture.nativeElement as HTMLElement;
  const show = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await show();
  const empty = el.querySelector("[data-testid=empty]")?.textContent ?? "";
  TestBed.inject(Deliver).apply("/s", {
    kind: "events",
    runs: [JSON.parse(readFileSync("src/app/deliver/fixtures/events-milestone.json", "utf8"))],
  });
  await show();
  return { el, empty };
}

describe("Deliver milestone in the Runs view (#2080)", () => {
  it.each([
    [false, true, false],
    [true, false, true],
    [null, false, false],
    [null, true, true],
  ])("deliver.enabled %s, loop found %s: offered %s", async (enabled, found, offered) => {
    const { el, empty } = await render(enabled, found);
    expect(el.querySelectorAll("[data-testid=group]")).toHaveLength(1);
    expect(el.querySelector("[data-testid=start]") !== null).toBe(offered);
    expect(empty.includes("Deliver milestone…")).toBe(offered);
  });
});
