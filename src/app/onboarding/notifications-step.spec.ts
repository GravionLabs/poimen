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
  const writes = () => bridge.invoke.mock.calls.filter(([c]) => String(c).startsWith("set_"));
  const detect = () => fixture.detectChanges();
  return { root, box, writes, detect, store };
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

  it("restores the switch when the write fails", async () => {
    const { box, detect, store } = await setup({}, true);
    box("blocked").click();
    detect();
    await vi.waitFor(() => expect(store.writeError()).toContain("denied"));
    detect();
    expect(box("blocked").checked).toBe(false);
  });
});
