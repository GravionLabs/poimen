// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { NotificationsStep } from "./notifications-step";
import { useTemplate } from "./testing.mock";

async function setup(settings: object = {}, fail = false) {
  const bridge = {
    invoke: vi.fn(async (command: string): Promise<unknown> => {
      if (command === "get_settings") return settings;
      if (fail) throw new Error("denied");
      return undefined;
    }),
    listen: vi.fn(async () => () => undefined),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: TauriBridge, useValue: bridge }] });
  useTemplate(NotificationsStep, "notifications-step");
  const store = TestBed.inject(SettingsStore);
  await store.start();
  const fixture = TestBed.createComponent(NotificationsStep);
  fixture.detectChanges();
  const root = fixture.nativeElement as HTMLElement;
  const box = (kind: string) =>
    root.querySelector<HTMLInputElement>(`[data-sound="${kind}"] input`)!;
  const notification = (key: string) =>
    root.querySelector<HTMLInputElement>(`[data-notification="${key}"] input`)!;
  const writes = () => bridge.invoke.mock.calls.filter(([c]) => String(c).startsWith("set_"));
  const detect = () => fixture.detectChanges();
  return { root, box, notification, writes, detect, store };
}

describe("NotificationsStep (#1497)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("shows both sounds as configured and writes nothing on open", async () => {
    const { box, writes, root } = await setup({ sounds: { blocked: true, done: false } });
    expect(box("blocked").checked).toBe(true);
    expect(box("done").checked).toBe(false);
    expect(root.querySelector(".detail")).toBeNull();
    expect(writes()).toEqual([]);
  });

  it("writes only the sound that was switched, on and off", async () => {
    const { box, writes, detect } = await setup();
    box("done").click();
    detect();
    box("done").click();
    box("blocked").click();
    expect(writes()).toEqual([
      ["set_sound", { kind: "done", value: true }],
      ["set_sound", { kind: "done", value: false }],
      ["set_sound", { kind: "blocked", value: true }],
    ]);
  });

  it("shows a configured sound file as on, and says what turning it off does", async () => {
    const { box, root, writes } = await setup({ sounds: { done: "~/ding.wav" } });
    expect(box("done").checked).toBe(true);
    expect(root.querySelector('[data-sound="done"] .detail')!.textContent).toContain("~/ding.wav");
    expect(root.querySelector('[data-sound="blocked"] .detail')).toBeNull();
    expect(writes()).toEqual([]);
  });

  const KINDS = ["blocked", "error", "done"];

  it("shows the system notifications as set and sends nothing on open (#2589)", async () => {
    const { notification, writes, root } = await setup({
      systemNotifications: { enabled: true, blocked: false, error: true, done: false },
    });
    expect(notification("enabled").checked).toBe(true);
    expect(KINDS.map((k) => notification(k).checked)).toEqual([false, true, false]);
    expect(KINDS.map((k) => notification(k).disabled)).toEqual([false, false, false]);
    expect(root.textContent!.replace(/\s+/g, " ")).toContain(
      "Settings > Backend > Notifications has a test button and the option to show the question " +
        "of the agent.",
    );
    expect(writes()).toEqual([]);
  });

  it("writes only the key of the switched system notification (#2589)", async () => {
    const { notification, writes, detect } = await setup();
    for (const key of ["done", "error", "blocked", "enabled"]) {
      notification(key).click();
      detect();
    }
    expect(writes()).toEqual([
      ["set_system_notification", { key: "done", on: true }],
      ["set_system_notification", { key: "error", on: false }],
      ["set_system_notification", { key: "blocked", on: false }],
      ["set_system_notification", { key: "enabled", on: false }],
    ]);
    expect(KINDS.map((k) => notification(k).disabled)).toEqual([true, true, true]);
    expect(KINDS.map((k) => notification(k).checked)).toEqual([false, false, true]);
  });

  it("restores a system notification switch when the write fails (#2589)", async () => {
    const { notification, detect, store } = await setup({}, true);
    notification("enabled").click();
    detect();
    await vi.waitFor(() => expect(store.writeError()).toContain("denied"));
    detect();
    expect(notification("enabled").checked).toBe(true);
    expect(notification("blocked").disabled).toBe(false);
  });

  it("restores the switch when the write fails", async () => {
    const { box, detect, store } = await setup({}, true);
    box("blocked").click();
    detect();
    await vi.waitFor(() => expect(store.writeError()).toContain("denied"));
    detect();
    expect(box("blocked").checked).toBe(false);
  });
});
