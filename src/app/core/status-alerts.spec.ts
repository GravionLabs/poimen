import { Injector } from "@angular/core";
import { describe, expect, it, vi } from "vitest";
import type { StatusChange } from "./attention";
import { Machines } from "./machines";
import { Sounds } from "./sounds";
import { StatusAlerts } from "./status-alerts";
import { SystemNotifications } from "./system-notifications";

function setup() {
  const play = vi.fn();
  const show = vi.fn();
  const injector = Injector.create({
    providers: [
      { provide: Sounds, useValue: { notify: play } },
      { provide: SystemNotifications, useValue: { notify: show } },
      {
        provide: Machines,
        useValue: { blockedReason: (id: string) => (id.startsWith("m::") ? "offline" : null) },
      },
      { provide: StatusAlerts, useClass: StatusAlerts },
    ],
  });
  return { alerts: injector.get(StatusAlerts), play, show };
}

const seen: StatusChange = { paneId: "a", status: "blocked" };
const hidden: StatusChange = { paneId: "b", status: "done" };
const offline: StatusChange = { paneId: "m::c", status: "error" };

describe("StatusAlerts", () => {
  it("gives one report to the sounds and to the system notifications", () => {
    const t = setup();
    t.alerts.report([seen, hidden, offline], new Set(["a"]));
    expect(t.play).toHaveBeenCalledExactlyOnceWith([hidden]);
    // A viewed pane counts for a notification: the window may be in the background.
    expect(t.show).toHaveBeenCalledExactlyOnceWith([seen, hidden]);
  });

  it("passes a snapshot without changes on, so each one consumes its first snapshot", () => {
    const t = setup();
    t.alerts.report([], new Set());
    expect(t.play).toHaveBeenCalledExactlyOnceWith([]);
    expect(t.show).toHaveBeenCalledExactlyOnceWith([]);
  });
});
