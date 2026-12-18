// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { tauri } from "../core/tauri.mock";
import { SandboxStatusLine } from "../machines-page/sandbox-status";
import { SANDBOX_GUIDE, SandboxSettingsSection } from "./sandbox-settings";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
beforeEach(() => tauri.reset());
afterEach(() => TestBed.resetTestingModule());

const read = (path: string) => readFileSync(`src/app/${path}`, "utf8");

function setup(state: "ready" | "unsupported") {
  tauri.answer("sandbox_status", () => ({ state, version: "0.0.83", reason: "not here" }));
  tauri.answer("sandbox_checks", () => [
    { id: "sandbox-socat", ok: false, detail: "not found on the login-shell PATH" },
  ]);
  TestBed.overrideComponent(SandboxSettingsSection, {
    set: {
      templateUrl: undefined,
      styles: [],
      template: read("settings-view/sandbox-settings.html"),
    },
  });
  TestBed.overrideComponent(SandboxStatusLine, {
    set: {
      templateUrl: undefined,
      styles: [],
      template: read("machines-page/sandbox-status.html"),
    },
  });
  const store = TestBed.inject(SettingsStore);
  store["_settings"].set({ ...DEFAULT_SETTINGS });
  const fixture = TestBed.createComponent(SandboxSettingsSection);
  const host = fixture.nativeElement as HTMLElement;
  const until = (expected: () => void) =>
    vi.waitFor(() => {
      fixture.detectChanges();
      expected();
    });
  return { host, store, until };
}

describe("sandbox settings", () => {
  it("shows the doctor checks and the experimental mark, and opens the guide", async () => {
    const { host, until } = setup("ready");
    const open = vi.spyOn(TestBed.inject(TauriBridge), "openUrl").mockResolvedValue();
    await until(() => expect(host.textContent).toContain("sandbox-socat"));
    expect(host.textContent).toContain("experimental");
    expect(host.textContent).toContain("warning");
    expect(host.textContent).not.toContain("not available on Windows");
    host.querySelector<HTMLButtonElement>("button.guide")!.click();
    expect(open).toHaveBeenCalledWith(SANDBOX_GUIDE);
  });

  it("writes the hosts as a list", async () => {
    const calls: unknown[] = [];
    tauri.answer("set_sandbox", (args) => {
      calls.push(args);
      return null;
    });
    const { host, until } = setup("ready");
    await until(() => expect(host.querySelector("input.sandbox-hosts")).not.toBeNull());
    const input = host.querySelector<HTMLInputElement>("input.sandbox-hosts")!;
    input.value = "GHES.example.com, *.jfrog.io,";
    input.dispatchEvent(new Event("change"));
    await until(() =>
      expect(calls).toEqual([{ profile: "none", hosts: ["ghes.example.com", "*.jfrog.io"] }]),
    );
  });

  it("is unavailable on Windows", async () => {
    const { host, until } = setup("unsupported");
    await until(() => expect(host.textContent).toContain("not available on Windows"));
    expect(host.querySelector<HTMLInputElement>("input.sandbox-hosts")!.disabled).toBe(true);
  });
});
