import { Injector } from "@angular/core";
import { describe, expect, it, vi } from "vitest";
import type { StatusChange } from "./attention";
import { Machines } from "./machines";
import { Sounds } from "./sounds";
import { StatusAlerts } from "./status-alerts";
import { SystemNotifications } from "./system-notifications";
import { TauriBridge } from "./tauri";

function setup() {
  const play = vi.fn();
  const show = vi.fn();
  const listeners = new Map<string, (id: string) => void>();
  const unlisten = vi.fn();
  const listen = vi.fn(async (event: string, handler: (id: string) => void) => {
    listeners.set(event, handler);
    return unlisten;
  });
  const injector = Injector.create({
    providers: [
      { provide: TauriBridge, useValue: { listen } },
      { provide: Sounds, useValue: { notify: play } },
      { provide: SystemNotifications, useValue: { notify: show } },
      {
        provide: Machines,
        useValue: { blockedReason: (id: string) => (id.startsWith("m::") ? "offline" : null) },
      },
      { provide: StatusAlerts, useClass: StatusAlerts },
    ],
  });
  const alerts = injector.get(StatusAlerts);
  const click = (id: string) => listeners.get("system-notification-click")?.(id);
  return { alerts, play, show, click, listen, unlisten, injector };
}

const seen: StatusChange = { paneId: "a", status: "blocked" };
const hidden: StatusChange = { paneId: "b", status: "done" };
const offline: StatusChange = { paneId: "m::c", status: "error" };

describe("StatusAlerts", () => {
  it("gives one report to the sounds and to the system notifications", () => {
    const t = setup();
    t.alerts.report([seen, hidden, offline], new Set(["a"]), () => {});
    expect(t.play).toHaveBeenCalledExactlyOnceWith([hidden]);
    // A viewed pane counts for a notification: the window may be in the background.
    expect(t.show).toHaveBeenCalledExactlyOnceWith([seen, hidden]);
  });

  it("passes a snapshot without changes on, so each one consumes its first snapshot", () => {
    const t = setup();
    t.alerts.report([], new Set(), () => {});
    expect(t.play).toHaveBeenCalledExactlyOnceWith([]);
    expect(t.show).toHaveBeenCalledExactlyOnceWith([]);
  });

  it("opens the pane of a clicked notification with the function of the latest report", () => {
    const t = setup();
    const before = vi.fn();
    const open = vi.fn();
    // Nothing to call yet: a click can only follow a report.
    t.click("a");
    t.alerts.report([], new Set(), before);
    t.alerts.report([], new Set(), open);
    expect(open).not.toHaveBeenCalled();
    t.click("a");
    expect(open).toHaveBeenCalledExactlyOnceWith("a");
    expect(before).not.toHaveBeenCalled();
    expect(t.listen).toHaveBeenCalledTimes(1);
  });

  it("removes the click listener when it is destroyed", async () => {
    const t = setup();
    t.injector.destroy();
    await vi.waitFor(() => expect(t.unlisten).toHaveBeenCalledTimes(1));
  });
});
