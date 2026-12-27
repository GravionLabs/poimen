import { Injector, signal } from "@angular/core";
import { describe, expect, it, vi } from "vitest";
import type { StatusChange } from "./attention";
import { DEFAULT_SETTINGS, SettingsStore } from "./settings";
import type { Snapshot, Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import {
  DEFAULT_SYSTEM_NOTIFICATIONS,
  type SystemNotificationSettings,
} from "./system-notification-settings";
import { notificationText, SystemNotifications, WINDOW_FOCUSED } from "./system-notifications";
import { TauriBridge } from "./tauri";

function terminal(id: string, over: Partial<Terminal> = {}): Terminal {
  return {
    terminal_id: id,
    tab_id: "t1",
    space_id: "s1",
    label: "fix-login",
    agent: "claude",
    agent_status: "blocked",
    ...over,
  } as Terminal;
}

function snapshotOf(...terminals: Terminal[]): Snapshot {
  return {
    spaces: [{ space_id: "s1", label: "ALPHA" }],
    tabs: [{ tab_id: "t1", space_id: "s1", label: "1" }],
    terminals,
  } as unknown as Snapshot;
}

const blocked: StatusChange = { paneId: "a", status: "blocked" };
const failed: StatusChange = { paneId: "a", status: "error" };
const done: StatusChange = { paneId: "a", status: "done" };

function setup(
  over: Partial<SystemNotificationSettings> = {},
  send: () => Promise<boolean> = async () => true,
) {
  const settings = signal({
    ...DEFAULT_SETTINGS,
    systemNotifications: { ...DEFAULT_SYSTEM_NOTIFICATIONS, ...over },
  });
  const invoke = vi.fn(send);
  const window = { focused: false };
  const snapshot = snapshotOf(terminal("a"), terminal("b"));
  let sessionStart: () => void = () => {};
  const injector = Injector.create({
    providers: [
      { provide: WINDOW_FOCUSED, useValue: () => window.focused },
      { provide: TauriBridge, useValue: { invoke } },
      { provide: SettingsStore, useValue: { settings } },
      {
        provide: SpacesStore,
        useValue: {
          all: () => snapshot,
          pane: (id: string) => snapshot.terminals.find((t) => t.terminal_id === id),
          onSessionStart: (l: () => void) => {
            sessionStart = l;
            return () => {};
          },
        },
      },
      { provide: SystemNotifications, useClass: SystemNotifications },
    ],
  });
  const notifications = injector.get(SystemNotifications);
  // The first snapshot of the session is silent; consume it, also an empty one.
  notifications.notify([]);
  const titles = () =>
    (invoke.mock.calls as unknown as [string, { title: string }][]).map(([, a]) => a.title);
  return {
    notifications,
    invoke,
    window,
    settings,
    titles,
    startSession: () => sessionStart(),
  };
}

describe("notificationText", () => {
  const text = (pane: Terminal, showQuestion = false, status: StatusChange["status"] = "blocked") =>
    notificationText(snapshotOf(pane), pane, status, showQuestion);

  it("names the agent and what happened, the space and the terminal", () => {
    expect(text(terminal("a"))).toEqual({
      title: "Claude Code is waiting for you",
      body: "ALPHA / fix-login",
    });
    expect(text(terminal("a"), false, "error").title).toBe("Claude Code failed");
    expect(text(terminal("a"), false, "done").title).toBe("Claude Code is done");
  });

  it("takes the agent of the hooks first and says An agent without one", () => {
    expect(text(terminal("a", { hook_agent: "codex" })).title).toBe("Codex CLI is waiting for you");
    expect(text(terminal("a", { agent: undefined })).title).toBe("An agent is waiting for you");
  });

  it("puts the machine of a remote pane in front", () => {
    expect(text(terminal("a", { machine: "build" })).body).toBe("build: ALPHA / fix-login");
  });

  const asking = terminal("a", {
    agent_message: "needs\u202e input",
    agent_question: { id: "q", kind: "question", text: "Which one?", choices: ["a"] },
  });

  it("keeps the question in the app unless showQuestion is on", () => {
    expect(text(asking).body).toBe("ALPHA / fix-login");
  });

  it("adds the open question, else the plain message, to a blocked notification", () => {
    expect(text(asking, true).body).toBe("ALPHA / fix-login: Which one?");
    const message = terminal("a", { agent_message: "needs\u202e input" });
    expect(text(message, true).body).toBe("ALPHA / fix-login: needs input");
  });

  it("adds nothing for an empty question or another status", () => {
    expect(text(terminal("a", { agent_message: "\u200b " }), true).body).toBe("ALPHA / fix-login");
    expect(text(terminal("a"), true).body).toBe("ALPHA / fix-login");
    expect(text(asking, true, "done").body).toBe("ALPHA / fix-login");
    expect(text(asking, true, "error").body).toBe("ALPHA / fix-login");
  });
});

describe("SystemNotifications", () => {
  it("sends one notification for a blocked or failed agent, none for a done one", () => {
    const t = setup();
    t.notifications.notify([blocked, { paneId: "b", status: "error" }]);
    expect(t.invoke).toHaveBeenCalledWith("system_notify", {
      title: "Claude Code is waiting for you",
      body: "ALPHA / fix-login",
      pane: "a",
    });
    expect(t.titles()).toEqual(["Claude Code is waiting for you", "Claude Code failed"]);
    t.notifications.notify([done]);
    expect(t.invoke).toHaveBeenCalledTimes(2);
  });

  it("follows the switch of each kind", () => {
    const t = setup({ blocked: false, error: false, done: true });
    t.notifications.notify([blocked, failed, done]);
    expect(t.titles()).toEqual(["Claude Code is done"]);
  });

  it("sends nothing with enabled off", () => {
    const t = setup({ enabled: false, done: true });
    t.notifications.notify([blocked, failed, done]);
    expect(t.invoke).not.toHaveBeenCalled();
  });

  it("sends nothing while the window is focused", () => {
    const t = setup();
    t.window.focused = true;
    t.notifications.notify([blocked]);
    expect(t.invoke).not.toHaveBeenCalled();
    t.window.focused = false;
    t.notifications.notify([blocked]);
    expect(t.invoke).toHaveBeenCalledTimes(1);
  });

  it("is silent for the first snapshot of a session, also after a reconnect", () => {
    const t = setup();
    t.startSession();
    t.notifications.notify([blocked]);
    expect(t.invoke).not.toHaveBeenCalled();
    t.startSession();
    t.notifications.notify([]);
    t.notifications.notify([blocked]);
    expect(t.invoke).toHaveBeenCalledTimes(1);
  });

  it("sends nothing for a pane the snapshot no longer has", () => {
    const t = setup();
    t.notifications.notify([{ paneId: "gone", status: "blocked" }]);
    expect(t.invoke).not.toHaveBeenCalled();
  });

  it("reads the settings at the moment of the status change", () => {
    const t = setup();
    t.settings.set({
      ...DEFAULT_SETTINGS,
      systemNotifications: { ...DEFAULT_SYSTEM_NOTIFICATIONS, blocked: false },
    });
    t.notifications.notify([blocked]);
    expect(t.invoke).not.toHaveBeenCalled();
  });

  it("logs a failed send and sends the next one", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const t = setup({}, async () => {
      throw new Error("no service");
    });
    t.notifications.notify([blocked]);
    await vi.waitFor(() =>
      expect(warn).toHaveBeenCalledWith(expect.stringContaining("no service")),
    );
    t.notifications.notify([blocked]);
    expect(t.invoke).toHaveBeenCalledTimes(2);
    await vi.waitFor(() => expect(warn).toHaveBeenCalledTimes(2));
    warn.mockRestore();
  });
});
