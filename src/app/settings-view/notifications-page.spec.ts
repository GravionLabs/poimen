// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { parseNotify } from "../core/notify-settings";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { NotificationsPage } from "./notifications-page";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => TestBed.resetTestingModule());

function setup(notify: unknown) {
  tauri.reset();
  TestBed.resetTestingModule();
  TestBed.overrideComponent(NotificationsPage, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/notifications-page.html", "utf8"),
    },
  });
  TestBed.inject(SettingsStore)["_settings"].set({
    ...DEFAULT_SETTINGS,
    notify: parseNotify(notify),
  });
  const fixture = TestBed.createComponent(NotificationsPage);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const test = (status: string) =>
    host.querySelector<HTMLButtonElement>(`button[aria-label="Test ${status} notification"]`)!;
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  return { fixture, host, test, settle };
}

describe("NotificationsPage", () => {
  it("shows what is configured and disables Test for a status without a hook", () => {
    const { host, test } = setup({
      blocked: { command: ["ntfy", "publish", "t", "{text}"] },
      done: {},
    });
    expect(host.textContent).toContain("ntfy publish t {text}");
    expect(host.textContent).toContain("Nothing configured.");
    expect(test("blocked").disabled).toBe(false);
    expect(test("done").disabled).toBe(true);
  });

  it("the Test button runs the hook through the backend and says so", async () => {
    const { host, test, settle } = setup({
      done: { url: "https://ntfy.sh/t" },
    });
    tauri.answer("notify_test", () => null);
    test("done").click();
    await settle();
    expect(tauri.calls("notify_test")).toEqual([{ status: "done" }]);
    expect(host.querySelector('[role="status"]')?.textContent).toContain("Sent");
  });

  it("shows the reason when the hook fails", async () => {
    const { host, test, settle } = setup({ blocked: { command: ["nope"] } });
    tauri.answer("notify_test", () => {
      throw new Error("notify command nope: not found");
    });
    test("blocked").click();
    await settle();
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("not found");
  });

  const system = (host: HTMLElement) =>
    host.querySelector<HTMLButtonElement>('button[aria-label="Send test system notification"]')!;

  it("shows the system notification row above the hook rows", () => {
    const { host } = setup({});
    const first = host.querySelector(".row-item")!;
    expect(first.textContent).toContain("System notification");
    expect(first.textContent).toContain("On macOS a banner appears only while another");
    expect(system(host).textContent).toContain("Send test");
  });

  it("Send test shows a system notification, is disabled meanwhile and says so", async () => {
    const { fixture, host, settle } = setup({});
    let answer!: (sent: boolean) => void;
    tauri.answer("system_notify", () => new Promise<boolean>((resolve) => (answer = resolve)));
    system(host).click();
    fixture.detectChanges();
    expect(system(host).disabled).toBe(true);
    answer(true);
    await vi.waitFor(async () => {
      await settle();
      expect(system(host).disabled).toBe(false);
    });
    expect(tauri.calls("system_notify")).toEqual([
      { title: "poimen", body: "This is a test notification." },
    ]);
    expect(host.querySelector('[role="status"]')?.textContent?.trim()).toBe("Sent.");
  });

  it("says that a notification was not sent when too many were", async () => {
    const { host, settle } = setup({});
    tauri.answer("system_notify", () => false);
    system(host).click();
    await settle();
    expect(host.querySelector('[role="status"]')?.textContent?.trim()).toBe(
      "Not sent: too many notifications in a short time.",
    );
  });

  it("shows the error of a system notification that failed", async () => {
    const { host, settle } = setup({});
    tauri.answer("system_notify", () => {
      throw new Error("no notification service");
    });
    system(host).click();
    await settle();
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("no notification service");
    expect(host.querySelector('[role="status"]')).toBeNull();
    expect(system(host).disabled).toBe(false);
  });
});
