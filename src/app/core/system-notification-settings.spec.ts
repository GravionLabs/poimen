import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, parseSettings } from "./settings";
import {
  DEFAULT_SYSTEM_NOTIFICATIONS,
  parseSystemNotifications,
} from "./system-notification-settings";

describe("parseSystemNotifications", () => {
  it("notifies about blocked and failed agents by default, without the question", () => {
    const defaults = {
      enabled: true,
      blocked: true,
      error: true,
      done: false,
      showQuestion: false,
    };
    expect(DEFAULT_SYSTEM_NOTIFICATIONS).toEqual(defaults);
    expect(DEFAULT_SETTINGS.systemNotifications).toEqual(defaults);
    for (const raw of [undefined, null, "off", {}])
      expect(parseSystemNotifications(raw)).toEqual(defaults);
  });

  it("reads every switch of the backend's settings", () => {
    const set = { enabled: false, blocked: false, error: false, done: true, showQuestion: true };
    expect(parseSettings({ systemNotifications: set }).systemNotifications).toEqual(set);
  });

  it("keeps the default for a value that is not a boolean", () => {
    const bad = { enabled: 0, blocked: "no", error: null, done: 1, showQuestion: "yes" };
    expect(parseSystemNotifications(bad)).toEqual(DEFAULT_SYSTEM_NOTIFICATIONS);
  });
});
