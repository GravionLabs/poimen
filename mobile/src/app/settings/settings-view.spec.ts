// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Bridge, NotificationPermission, PhoneSettings } from "../bridge";
import { By } from "@angular/platform-browser";
import { SettingsView } from "./settings-view";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

async function setup(
  permission: NotificationPermission,
  settings: PhoneSettings,
  setStayConnected: (on: boolean) => Promise<PhoneSettings> = (on) =>
    Promise.resolve({ ...settings, stayConnected: on }),
) {
  const bridge = {
    notificationPermission: vi.fn((ask: boolean) =>
      Promise.resolve<NotificationPermission>(ask ? "granted" : permission),
    ),
    settings: vi.fn(() => Promise.resolve(settings)),
    setStayConnected: vi.fn(setStayConnected),
  };
  TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: bridge }] });
  const fixture = TestBed.createComponent(SettingsView);
  const closed = vi.fn();
  fixture.componentInstance.closed.subscribe(closed);
  const settle = async () => {
    // The view reads the permission and the settings together: a few turns of the queue.
    await new Promise((resolve) => setTimeout(resolve));
    await fixture.whenStable();
    fixture.detectChanges();
  };
  fixture.detectChanges();
  await settle();
  return { fixture, el: fixture.nativeElement as HTMLElement, bridge, closed, settle };
}

const ANDROID: PhoneSettings = { stayConnected: false, canStayConnected: true };
const IPHONE: PhoneSettings = { stayConnected: false, canStayConnected: false };

describe("SettingsView", () => {
  it("says that a closed app gets nothing and names the machine's notify hook", async () => {
    const { el } = await setup("granted", IPHONE);
    const text = el.querySelector(".closed-app")?.textContent ?? "";
    expect(text).toContain("With the app closed, nothing reaches the phone.");
    expect(text).toContain("notify.blocked");
    expect(text).toContain("notify.done");
  });

  it("asks to notify while it was not decided, and says when it is off", async () => {
    const asked = await setup("prompt", IPHONE);
    asked.el.querySelector<HTMLButtonElement>(".allow")!.click();
    await asked.settle();
    expect(asked.bridge.notificationPermission).toHaveBeenCalledWith(true);
    expect(asked.el.querySelector(".allow")).toBeNull();
    expect(asked.el.querySelector(".permission")?.textContent).toContain(
      "The phone notifies when an agent waits or is done",
    );
    TestBed.resetTestingModule();

    const denied = await setup("denied", IPHONE);
    expect(denied.el.querySelector(".allow")).toBeNull();
    expect(denied.el.querySelector(".permission")?.textContent).toContain(
      "Notifications are off for poimen in the phone's settings.",
    );
  });

  it("closes with the back button and with back of the shell, which a swipe emits", async () => {
    const { fixture, el, closed } = await setup("granted", IPHONE);
    const back = [...el.querySelectorAll<HTMLButtonElement>("header button")];
    expect(back.map((b) => b.getAttribute("aria-label"))).toEqual(["Back"]);
    back[0].click();
    expect(closed).toHaveBeenCalledTimes(1);
    const shell = fixture.debugElement.query(By.css("hx-mobile-shell"));
    expect(shell.componentInstance.edgeSwipe()).toBe(true);
    shell.triggerEventHandler("back");
    expect(closed).toHaveBeenCalledTimes(2);
  });

  it("puts the closed app's text and the switch's hint in the footers of their groups", async () => {
    const { el } = await setup("granted", ANDROID);
    const footer = (group: string) => {
      const id = el.querySelector(`.${group}[role="group"]`)?.getAttribute("aria-describedby");
      return el.querySelector(`#${id}`)?.textContent;
    };
    expect(footer("notifications")).toContain("With the app closed, nothing reaches the phone.");
    expect(footer("background")).toContain("uses more battery");
    const box = el.querySelector(".stay-connected")!;
    expect(el.querySelector(`#${box.getAttribute("aria-describedby")}`)?.textContent).toContain(
      "uses more battery",
    );
  });

  it("offers to stay connected only where the platform can", async () => {
    const iphone = await setup("granted", IPHONE);
    expect(iphone.el.querySelector(".stay-connected")).toBeNull();
    TestBed.resetTestingModule();
    const android = await setup("granted", ANDROID);
    const box = android.el.querySelector<HTMLInputElement>(".stay-connected")!;
    expect(box.checked).toBe(false);
    box.click();
    await android.settle();
    expect(android.bridge.setStayConnected).toHaveBeenCalledWith(true);
    expect(box.checked).toBe(true);
  });

  it("turns the switch back and says why when staying connected fails", async () => {
    const { el, settle } = await setup("granted", ANDROID, () =>
      Promise.reject("the background service could not start"),
    );
    const box = el.querySelector<HTMLInputElement>(".stay-connected")!;
    box.click();
    await settle();
    expect(box.checked).toBe(false);
    expect(el.querySelector(".error")?.textContent).toContain(
      "the background service could not start",
    );
  });
});
