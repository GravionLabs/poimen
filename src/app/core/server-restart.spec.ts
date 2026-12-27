// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SpacesStore, type BackendStatus } from "./spaces-store";
import { Schedules } from "./schedules";
import { AgentConfirm } from "./agent-confirm";
import { AgentGrants } from "./agent-grants";
import { AgentPrompts } from "./agent-prompt";
import { NotificationCenter } from "./notification-center";
import { SpaceActions } from "./space-actions";
import { QuitGuard } from "./quit-guard";
import { ServerRestart, serverNotice } from "./server-restart";
import { TauriBridge } from "./tauri";

const outdated: BackendStatus = {
  state: "outdated",
  reason: null,
  running: "0.11.0",
  bundled: "0.12.0",
};

type Pane = { terminal_id: string; label?: string; survives_restart?: boolean };

/** The answer of the fake `auto_restart_server`; by default the backend holds the restart. */
type Auto = () => Promise<unknown>;
const held: Auto = async () => ({
  state: "held",
  reason: "1 write grant(s) are active",
});

function setup(
  status: BackendStatus | null,
  invoke = vi.fn(),
  terminals: Pane[] = [{ terminal_id: "t1", label: "build" }, { terminal_id: "t2" }],
  schedules = 0,
  auto: Auto = held,
) {
  const backend = signal<BackendStatus | null>(status);
  const ensureBackend = vi.fn(async () => backend.set({ state: "running", reason: null }));
  const losses = signal(0);
  const recovered = vi.fn(async (next: BackendStatus) => backend.set(next));
  const recoveryStopped = vi.fn();
  const store = {
    backend,
    losses,
    recovered,
    recoveryStopped,
    ensureBackend,
    snapshot: signal({ spaces: [], tabs: [], terminals }),
  };
  const autoRestart = vi.fn(auto);
  const notify = vi.fn();
  const drafts = signal<ReadonlySet<string>>(new Set());
  const grantAsks = signal(0);
  const confirmAsks = signal(0);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: TauriBridge,
        useValue: {
          invoke: (...args: unknown[]) =>
            args[0] === "auto_restart_server" ? autoRestart() : invoke(...args),
        },
      },
      { provide: SpacesStore, useValue: store },
      {
        provide: Schedules,
        useValue: { active: signal(Array.from({ length: schedules })) },
      },
      { provide: AgentPrompts, useValue: { drafts } },
      { provide: AgentGrants, useValue: { waiting: grantAsks } },
      { provide: AgentConfirm, useValue: { waiting: confirmAsks } },
      { provide: SpaceActions, useValue: { notify } },
    ],
  });
  return {
    restart: TestBed.inject(ServerRestart),
    invoke,
    ensureBackend,
    backend,
    autoRestart,
    notify,
    drafts,
    grantAsks,
    confirmAsks,
    losses,
    recovered,
    recoveryStopped,
    notifications: TestBed.inject(NotificationCenter),
  };
}

describe("serverNotice", () => {
  it("names both versions of an outdated server", () => {
    expect(serverNotice(outdated)).toBe("poimen-server 0.11.0 is running, 0.12.0 is installed");
  });

  it("says a server with another protocol does not match", () => {
    const notice = serverNotice({
      state: "incompatible",
      reason: null,
      running: "0.5.0",
      protocol: 2,
    });
    expect(notice).toContain("0.5.0");
    expect(notice).toContain("protocol 2");
    expect(notice).toContain("does not match");
  });

  it("is empty for every other state", () => {
    expect(serverNotice(null)).toBeNull();
    expect(serverNotice({ state: "running", reason: null })).toBeNull();
    expect(serverNotice({ state: "failed", reason: "x" })).toBeNull();
  });
});

describe("ServerRestart", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("offers the notice for an outdated server and Later hides it for the session", () => {
    const { restart, invoke } = setup(outdated);
    expect(restart.notice()).toContain("0.11.0");
    restart.later();
    expect(restart.notice()).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("stops nothing until the confirmation, which names the terminals", () => {
    const { restart, invoke } = setup(outdated);
    restart.askRestart();
    expect(restart.action()).toBe("restart");
    expect(restart.terminals()).toEqual(["build", "t2"]);
    restart.cancel();
    expect(restart.action()).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("a restart ends only the terminals the next server does not adopt, a quit all", () => {
    const panes = [
      { terminal_id: "t1", label: "build", survives_restart: true },
      { terminal_id: "t2", survives_restart: true },
      { terminal_id: "t3", label: "old" },
    ];
    const { restart } = setup(outdated, vi.fn(), panes);
    restart.askRestart();
    expect(restart.terminals()).toEqual(["old"]);
    expect(restart.kept()).toBe(2);
    restart.askQuit();
    expect(restart.terminals()).toEqual(["build", "t2", "old"]);
    expect(restart.kept()).toBe(0);
  });

  it("a restart with every terminal in a host ends none", () => {
    const panes = [{ terminal_id: "t1", survives_restart: true }];
    const { restart } = setup(outdated, vi.fn(), panes);
    restart.askRestart();
    expect(restart.terminals()).toEqual([]);
    expect(restart.kept()).toBe(1);
  });

  it("restarts after the confirmation and checks the backend again", async () => {
    const invoke = vi.fn(async () => ({ state: "started", reason: null }));
    const { restart, ensureBackend } = setup(outdated, invoke);
    restart.askRestart();
    await restart.confirm();
    expect(invoke).toHaveBeenCalledWith("restart_server");
    expect(ensureBackend).toHaveBeenCalled();
    expect(restart.action()).toBeNull();
    expect(restart.notice()).toBeNull();
  });

  it("keeps the confirmation open with the error when the restart fails", async () => {
    const invoke = vi.fn(async () => ({
      state: "failed",
      reason: "did not stop",
    }));
    const { restart, ensureBackend } = setup(outdated, invoke);
    restart.askRestart();
    await restart.confirm();
    expect(restart.error()).toBe("did not stop");
    expect(restart.action()).toBe("restart");
    expect(ensureBackend).not.toHaveBeenCalled();
  });

  it("quits and stops the server only after the confirmation", async () => {
    const invoke = vi.fn(async () => undefined);
    const { restart } = setup({ state: "running", reason: null }, invoke);
    restart.askQuit();
    expect(restart.action()).toBe("quit");
    expect(invoke).not.toHaveBeenCalled();
    await restart.confirm();
    expect(invoke).toHaveBeenCalledWith("quit_and_stop_server");
  });

  it("does not quit while the question about unsaved files is declined", async () => {
    const { restart, invoke } = setup(outdated);
    TestBed.inject(QuitGuard).check = async () => false;
    restart.askQuit();
    await restart.confirm();
    expect(invoke).not.toHaveBeenCalled();
    expect(restart.action()).toBe("quit");
    expect(restart.busy()).toBe(false);
  });

  it("says on a quit how many schedules stop, not on a restart", () => {
    const { restart } = setup(outdated, vi.fn(), [], 2);
    restart.askQuit();
    expect(restart.schedulesNote()).toBe(
      "2 schedules stop until the server runs again; runs missed for more than 12 hours are not caught up.",
    );
    restart.askRestart();
    expect(restart.schedulesNote()).toBeNull();
    const one = setup(outdated, vi.fn(), [], 1).restart;
    one.askQuit();
    expect(one.schedulesNote()).toMatch(/^1 schedule stops until/);
  });

  it("says nothing about schedules without an active one", () => {
    const { restart } = setup(outdated);
    restart.askQuit();
    expect(restart.schedulesNote()).toBeNull();
  });

  it("shows a rejected quit and stays open", async () => {
    const invoke = vi.fn(() => Promise.reject("could not stop"));
    const { restart } = setup({ state: "running", reason: null }, invoke);
    restart.askQuit();
    await restart.confirm();
    expect(restart.error()).toBe("could not stop");
    expect(restart.action()).toBe("quit");
  });

  it("restarts an outdated server by itself when nothing is lost and says so", async () => {
    const restarted: Auto = async () => ({ state: "restarted", reason: null });
    const { restart, autoRestart, ensureBackend, notify, invoke } = setup(
      outdated,
      vi.fn(),
      [{ terminal_id: "t1", survives_restart: true }],
      0,
      restarted,
    );
    await restart.autoRestart();
    expect(autoRestart).toHaveBeenCalledTimes(1);
    expect(invoke).not.toHaveBeenCalled();
    expect(restart.action()).toBeNull();
    expect(ensureBackend).toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith(
      expect.stringContaining("restarted poimen-server 0.11.0 as 0.12.0"),
      "success",
    );
    expect(restart.notice()).toBeNull();
  });

  it("asks the backend on its own once the server is outdated", async () => {
    const { autoRestart } = setup(outdated);
    TestBed.tick();
    await vi.waitFor(() => expect(autoRestart).toHaveBeenCalledTimes(1));
  });

  it("decides once per app session", async () => {
    const { restart, autoRestart, backend } = setup(outdated);
    await restart.autoRestart();
    backend.set({ ...outdated });
    await restart.autoRestart();
    expect(autoRestart).toHaveBeenCalledTimes(1);
  });

  it("keeps the notice and the confirmation when the backend holds the restart", async () => {
    const { restart, notify, ensureBackend } = setup(outdated);
    await restart.autoRestart();
    expect(restart.notice()).toBe("poimen-server 0.11.0 is running, 0.12.0 is installed");
    expect(notify).not.toHaveBeenCalled();
    expect(ensureBackend).not.toHaveBeenCalled();
    restart.askRestart();
    expect(restart.action()).toBe("restart");
  });

  it("does not ask the backend while a draft or a question of this app is live", async () => {
    for (const live of ["drafts", "grantAsks", "confirmAsks"] as const) {
      const env = setup(outdated);
      if (live === "drafts") env.drafts.set(new Set(["t1"]));
      else env[live].set(1);
      await env.restart.autoRestart();
      expect(env.autoRestart, live).not.toHaveBeenCalled();
      expect(env.restart.notice(), live).toContain("0.11.0");
    }
  });

  it("shows the notice with the error of a failed automatic restart", async () => {
    const failed: Auto = async () => ({
      state: "failed",
      reason: "poimen-server 0.11.0 still runs after the restart",
    });
    const { restart, backend, ensureBackend } = setup(outdated, vi.fn(), [], 0, failed);
    ensureBackend.mockImplementation(async () => backend.set({ ...outdated }));
    await restart.autoRestart();
    expect(restart.notice()).toBe(
      "poimen-server 0.11.0 is running, 0.12.0 is installed; the automatic restart failed: poimen-server 0.11.0 still runs after the restart",
    );
  });

  it("shows a rejected automatic restart in the notice", async () => {
    const { restart } = setup(outdated, vi.fn(), [], 0, () => Promise.reject("socket gone"));
    await restart.autoRestart();
    expect(restart.notice()).toContain("the automatic restart failed: socket gone");
  });

  it("never restarts an incompatible or current server by itself", async () => {
    for (const status of [
      { state: "incompatible", reason: null, running: "0.5.0", protocol: 2 },
      { state: "running", reason: null },
    ] satisfies BackendStatus[]) {
      const { restart, autoRestart } = setup(status);
      TestBed.tick();
      await restart.autoRestart();
      expect(autoRestart).not.toHaveBeenCalled();
    }
  });
});

describe("ServerRestart after the connection ended", () => {
  const running: BackendStatus = { state: "running", reason: null };

  async function lose(answer: () => Promise<unknown>) {
    const invoke = vi.fn(answer);
    const fake = setup(running, invoke);
    fake.losses.set(1);
    TestBed.tick();
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("recover_server"));
    // The command's answer is handled in the microtasks after it.
    await (invoke.mock.results[0]!.value as Promise<unknown>).catch(() => undefined);
    for (let i = 0; i < 5; i++) await Promise.resolve();
    return { ...fake, invoke };
  }

  it("says in the notification center that the crashed server was started again", async () => {
    const started: BackendStatus = { state: "started", reason: null };
    const fake = await lose(async () => ({
      state: "started",
      log: "/s/server.log",
      status: started,
    }));
    expect(fake.recovered).toHaveBeenCalledWith(started);
    expect(fake.notifications.entries().map((e) => e.message)).toEqual([
      "poimen-server ended unexpectedly and was started again; see /s/server.log",
    ]);
    expect(fake.recoveryStopped).not.toHaveBeenCalled();
  });

  it("connects to a server another client started without a notification", async () => {
    const fake = await lose(async () => ({
      state: "connected",
      status: running,
    }));
    expect(fake.recovered).toHaveBeenCalledWith(running);
    expect(fake.notifications.entries()).toEqual([]);
  });

  it("does nothing for a wanted stop or an unknown end", async () => {
    const fake = await lose(async () => ({ state: "ignored", status: null }));
    expect(fake.recovered).not.toHaveBeenCalled();
    expect(fake.recoveryStopped).not.toHaveBeenCalled();
    expect(fake.notifications.entries()).toEqual([]);
  });

  it.each(["held", "failed"])("hands the reason of a %s start to the sidebar", async (state) => {
    const fake = await lose(async () => ({ state, reason: "no luck" }));
    expect(fake.recoveryStopped).toHaveBeenCalledWith("no luck");
    expect(fake.notifications.entries()).toEqual([]);
  });

  it("shows an error of the command as the reason", async () => {
    const fake = await lose(async () => {
      throw "gone";
    });
    expect(fake.recoveryStopped).toHaveBeenCalledWith("gone");
  });
});
