import { Injector } from "@angular/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "./attention";
import { NotificationCenter } from "./notification-center";
import type { Terminal, Snapshot } from "./snapshot";
import { SpacesStore, REFRESH_DEBOUNCE_MS } from "./spaces-store";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const pane = (terminal_id: string, over: Partial<Terminal> = {}): Terminal => ({
  terminal_id,
  tab_id: "w1:t1",
  space_id: "w1",
  agent_status: "idle",
  ...over,
});

const snapshot = (...terminals: Terminal[]): Snapshot => ({
  spaces: [{ space_id: "w1", label: "One", number: 1, agent_status: "idle" }],
  tabs: [{ tab_id: "w1:t1", space_id: "w1", label: "main", number: 1, agent_status: "idle" }],
  terminals,
});

/** A promise the test settles by hand, to hold a `snapshot` call open. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

describe("SpacesStore", () => {
  let injector: ReturnType<typeof Injector.create>;
  let store: SpacesStore;

  beforeEach(() => {
    vi.useFakeTimers();
    tauri.reset();
    tauri.answer("snapshot", () => snapshot(pane("w1:p1")));
    injector = Injector.create({ providers: [TauriBridge, SpacesStore] });
    store = injector.get(SpacesStore);
  });

  afterEach(() => {
    injector.destroy();
    vi.useRealTimers();
  });

  it("keeps the pull requests of the newer read when an older one answers last", async () => {
    const older = deferred<Record<string, { number: number }>>();
    tauri.answer("snapshot", () => snapshot(pane("w1:p1", { cwd: "/src/a" })));
    tauri.answer("branch_pulls", () => older.promise);
    await store.start();
    await vi.advanceTimersByTimeAsync(0);

    tauri.answer("snapshot", () =>
      snapshot(pane("w1:p1", { cwd: "/src/a" }), pane("w1:p2", { cwd: "/src/b" })),
    );
    tauri.answer("branch_pulls", () => ({ "/src/a": { number: 1 }, "/src/b": { number: 2 } }));
    await store.refresh();
    await vi.advanceTimersByTimeAsync(0);
    older.resolve({ "/src/a": { number: 1 } });
    await vi.advanceTimersByTimeAsync(0);

    expect(tauri.calls("branch_pulls")).toEqual([
      { dirs: ["/src/a"] },
      { dirs: ["/src/a", "/src/b"] },
    ]);
    expect([...store.pulls().keys()]).toEqual(["/src/a", "/src/b"]);
  });

  it("drops an older pull request answer after a newer read without directories", async () => {
    const older = deferred<Record<string, { number: number }>>();
    tauri.answer("snapshot", () => snapshot(pane("w1:p1", { cwd: "/src/a" })));
    tauri.answer("branch_pulls", () => older.promise);
    await store.start();
    await vi.advanceTimersByTimeAsync(0);

    tauri.answer("snapshot", () => snapshot());
    await store.refresh();
    await vi.advanceTimersByTimeAsync(0);
    older.resolve({ "/src/a": { number: 1 } });
    await vi.advanceTimersByTimeAsync(0);

    expect(store.pulls().size).toBe(0);
  });

  it("starts empty", () => {
    expect(store.snapshot()).toEqual({ spaces: [], tabs: [], terminals: [] });
    expect(store.tree()).toEqual([]);
    expect(store.connectionError()).toBeNull();
  });

  it("loads the first snapshot on start and listens once", async () => {
    await store.start();
    await store.start();

    expect(store.snapshot().terminals.map((p) => p.terminal_id)).toEqual(["w1:p1"]);
    expect(store.pane("w1:p1")?.agent_status).toBe("idle");
    expect(store.pane("w1:p9")).toBeUndefined();
    expect(tauri.listen).toHaveBeenCalledTimes(1);
    expect(tauri.calls("snapshot")).toHaveLength(1);
  });

  it("reads the server and app versions, the server once per connection", async () => {
    tauri.answer("backend_info", () => ({ version: "0.9.5", protocol: 22, supported: 22 }));
    tauri.answer("app_version", () => "0.2.0");
    await store.start();
    await store.refresh();

    expect(store.info()?.version).toBe("0.9.5");
    await vi.waitFor(() => expect(store.appVersion()).toBe("0.2.0"));
    expect(tauri.calls("backend_info")).toHaveLength(1);
  });

  it("reads the release channel of the build, stable when it cannot say", async () => {
    tauri.answer("app_channel", () => "rc");
    await store.start();
    await vi.waitFor(() => expect(store.appChannel()).toBe("rc"));
  });

  it("reads that the build does not update itself", async () => {
    tauri.answer("app_updates", () => false);
    await store.start();
    await vi.waitFor(() => expect(store.appUpdates()).toBe(false));
  });

  it("keeps updates on when the backend cannot say", async () => {
    tauri.answer("app_updates", () => {
      throw new Error("no command");
    });
    await store.start();
    await store.refresh();
    expect(store.appUpdates()).toBe(true);
  });

  it("keeps the stable channel for an unknown or failing answer", async () => {
    tauri.answer("app_channel", () => {
      throw new Error("no command");
    });
    await store.start();
    await store.refresh();
    expect(store.appChannel()).toBe("stable");
  });

  it("leaves the version unknown without an error when herdr cannot say", async () => {
    tauri.answer("backend_info", () => {
      throw new Error("no socket");
    });
    await store.start();

    expect(store.info()).toBeNull();
    expect(store.connectionError()).toBeNull();
  });

  it("collapses a burst of events into one re-read after the debounce", async () => {
    await store.start();
    tauri.invoke.mockClear();

    tauri.emit("backend", { kind: "pane.created", data: null });
    tauri.emit("backend", { kind: "tab.renamed", data: null });
    tauri.emit("backend", { kind: "pane.closed", data: null });
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS - 1);
    expect(tauri.calls("snapshot")).toHaveLength(0);

    await vi.advanceTimersByTimeAsync(1);
    expect(tauri.calls("snapshot")).toHaveLength(1);
  });

  it("re-reads the snapshot when a server tab changed or closed", async () => {
    await store.start();
    tauri.invoke.mockClear();

    tauri.emit("backend", { kind: "tab.changed", data: null });
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);
    expect(tauri.calls("snapshot")).toHaveLength(1);

    tauri.emit("backend", { kind: "tab.closed", data: null });
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);
    expect(tauri.calls("snapshot")).toHaveLength(2);
  });

  it("resolves a call during a running re-read only after the queued re-read finished", async () => {
    const first = deferred<Snapshot>();
    tauri.answer("snapshot", () => first.promise);
    void store.refresh();
    tauri.answer("snapshot", () => snapshot(pane("w1:p1"), pane("w1:p2")));
    let resolved = false;
    const waiting = store.refresh().then(() => (resolved = true));
    first.resolve(snapshot(pane("w1:p1")));
    await Promise.resolve();
    expect(resolved).toBe(false);
    await waiting;
    expect(store.snapshot().terminals).toHaveLength(2);
  });

  it("queues exactly one more re-read for calls during a running one", async () => {
    const first = deferred<Snapshot>();
    tauri.answer("snapshot", () => first.promise);
    const running = store.refresh();

    tauri.answer("snapshot", () => snapshot(pane("w1:p1"), pane("w1:p2")));
    void store.refresh();
    void store.refresh();
    expect(tauri.calls("snapshot")).toHaveLength(1);

    first.resolve(snapshot(pane("w1:p1")));
    await running;
    await vi.runAllTimersAsync();

    expect(tauri.calls("snapshot")).toHaveLength(2);
    expect(store.snapshot().terminals).toHaveLength(2);
  });

  it("applies an agent status change at once and re-reads afterwards", async () => {
    tauri.answer("snapshot", () => snapshot(pane("w1:p1"), pane("w1:p2")));
    await store.start();

    tauri.emit("backend", {
      kind: "terminal.agent_status_changed",
      data: { terminal_id: "w1:p2", agent_status: "blocked" },
    });

    expect(store.pane("w1:p2")?.agent_status).toBe("blocked");
    expect(store.pane("w1:p1")?.agent_status).toBe("idle");
    expect(store.waiting()).toBe(1);

    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);
    expect(tauri.calls("snapshot")).toHaveLength(2);
  });

  it("gives one notification when an event arrives between a read and its answer", async () => {
    tauri.answer("snapshot", () => snapshot(pane("w1:p1", { agent_status: "working" })));
    await store.start();
    const attention = new Attention();
    const center = new NotificationCenter();
    const observe = () => {
      const statuses = new Map([...store.panes()].map(([id, p]) => [id, p.agent_status] as const));
      center.record(attention.observe(statuses, new Set()), (id) => id, 1);
    };
    observe();

    const pending = deferred<Snapshot>();
    tauri.answer("snapshot", () => pending.promise);
    const read = store.refresh();
    tauri.emit("backend", {
      kind: "terminal.agent_status_changed",
      data: { terminal_id: "w1:p1", agent_status: "done", agent_message: "all green" },
    });
    observe();
    pending.resolve(snapshot(pane("w1:p1", { agent_status: "working" })));
    await read;
    observe();
    expect(store.pane("w1:p1")).toMatchObject({
      agent_status: "done",
      agent_message: "all green",
    });

    tauri.answer("snapshot", () => snapshot(pane("w1:p1", { agent_status: "done" })));
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);
    observe();

    expect(center.entries().map((e) => [e.paneId, e.status])).toEqual([["w1:p1", "done"]]);
  });

  it("takes the status of a read that started after an event, also without a status time", async () => {
    await store.start();
    tauri.emit("backend", {
      kind: "terminal.agent_status_changed",
      data: { terminal_id: "w1:p1", agent_status: "blocked" },
    });
    tauri.answer("snapshot", () => snapshot(pane("w1:p1", { agent_status: "working" })));

    await store.refresh();

    expect(store.pane("w1:p1")?.agent_status).toBe("working");
  });

  it("ignores a status change without pane id or status", async () => {
    await store.start();
    const before = store.snapshot();

    tauri.emit("backend", {
      kind: "terminal.agent_status_changed",
      data: { terminal_id: "w1:p1" },
    });
    tauri.emit("backend", { kind: "terminal.agent_status_changed", data: null });

    expect(store.snapshot()).toBe(before);
  });

  it("tracks the connection: disconnected without re-read, connected with one", async () => {
    await store.start();
    tauri.invoke.mockClear();

    tauri.emit("backend", { kind: "poimen.disconnected", data: { reason: "socket gone" } });
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);
    expect(store.connectionError()).toBe("socket gone");
    expect(store.connection()).toEqual({ state: "reconnecting", reason: "socket gone" });
    expect(tauri.calls("snapshot")).toHaveLength(0);

    tauri.emit("backend", { kind: "poimen.connected", data: null });
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);
    expect(store.connectionError()).toBeNull();
    expect(store.connection()).toEqual({ state: "connected" });
    expect(tauri.calls("snapshot")).toHaveLength(1);
  });

  it("follows server.awake_changed and forgets it when the server goes", async () => {
    await store.start();
    expect(store.awake()).toBe(false);
    tauri.emit("backend", { kind: "server.awake_changed", data: { awake: true } });
    expect(store.awake()).toBe(true);
    tauri.emit("backend", { kind: "server.awake_changed", data: { awake: false } });
    expect(store.awake()).toBe(false);
    tauri.emit("backend", { kind: "server.awake_changed", data: { awake: true } });
    tauri.emit("backend", { kind: "poimen.disconnected", data: { reason: "gone" } });
    expect(store.awake()).toBe(false);
  });

  it("reports a failed re-read as not reachable and keeps the last snapshot", async () => {
    await store.start();
    tauri.answer("snapshot", () => {
      throw "connection refused";
    });

    await store.refresh();

    expect(store.connectionError()).toBe("connection refused");
    expect(store.connection()).toEqual({ state: "unreachable", reason: "connection refused" });
    expect(store.snapshot().terminals.map((p) => p.terminal_id)).toEqual(["w1:p1"]);
  });

  it("stops listening and drops a pending re-read when destroyed", async () => {
    await store.start();
    tauri.invoke.mockClear();
    tauri.emit("backend", { kind: "pane.created", data: null });

    injector.destroy();
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);

    expect(tauri.unlisten).toHaveBeenCalledWith("backend");
    expect(tauri.calls("snapshot")).toHaveLength(0);
    injector = Injector.create({ providers: [TauriBridge, SpacesStore] }); // afterEach destroys again
  });

  it("asks the backend to start herdr at start and exposes no failure when it runs", async () => {
    tauri.answer("ensure_backend", () => ({ state: "started", reason: null }));
    await store.start();
    expect(tauri.calls("ensure_backend")).toHaveLength(1);
    expect(store.backend()?.state).toBe("started");
    expect(store.startFailure()).toBeNull();
  });

  it("shows why herdr could not be started and retries only on request", async () => {
    tauri.answer("ensure_backend", () => ({
      state: "failed",
      reason: "`herdr` was not found on PATH",
    }));
    await store.start();
    expect(store.startFailure()).toBe("`herdr` was not found on PATH");
    expect(tauri.calls("ensure_backend")).toHaveLength(1);
    tauri.answer("ensure_backend", () => ({ state: "running", reason: null }));
    await store.ensureBackend();
    expect(tauri.calls("ensure_backend")).toHaveLength(2);
    expect(store.startFailure()).toBeNull();
  });

  it("turns a rejected start call into a failure", async () => {
    tauri.answer("ensure_backend", () => {
      throw "boom";
    });
    await store.start();
    expect(store.startFailure()).toBe("boom");
  });

  it("has one disconnected message per state and none while connected", async () => {
    tauri.answer("ensure_backend", () => ({ state: "running", reason: null }));
    await store.start();
    expect(store.disconnected()).toBeNull();

    tauri.emit("backend", { kind: "poimen.disconnected", data: { reason: "socket gone" } });
    expect(store.disconnected()).toBe("poimen connection lost, reconnecting: socket gone");

    tauri.emit("backend", { kind: "poimen.connected", data: null });
    expect(store.disconnected()).toBeNull();

    tauri.answer("snapshot", () => {
      throw "connection refused";
    });
    await store.refresh();
    expect(store.disconnected()).toBe("poimen not reachable: connection refused");
  });

  it("prefers a failed start over the connection error it causes", async () => {
    tauri.answer("ensure_backend", () => ({ state: "failed", reason: "no server" }));
    tauri.answer("snapshot", () => {
      throw "connection refused";
    });
    await store.start();
    expect(store.disconnected()).toBe("poimen was not started: no server");
  });

  it("is null once the server connects after a failed start", async () => {
    tauri.answer("ensure_backend", () => ({ state: "failed", reason: "timeout" }));
    tauri.answer("snapshot", () => {
      throw "connection refused";
    });
    await store.start();
    expect(store.disconnected()).toBe("poimen was not started: timeout");

    tauri.answer("snapshot", () => snapshot(pane("w1:p1")));
    tauri.emit("backend", { kind: "poimen.connected", data: null });
    await store.refresh();
    expect(store.connection().state).toBe("connected");
    expect(store.disconnected()).toBeNull();
  });

  it("names poimen in the messages of a start that failed without a reason", async () => {
    tauri.answer("ensure_backend", () => ({ state: "failed", reason: "no server" }));
    tauri.answer("snapshot", () => {
      throw "connection refused";
    });
    await store.start();
    expect(store.disconnected()).toBe("poimen was not started: no server");

    tauri.answer("ensure_backend", () => ({ state: "failed", reason: null }));
    await store.ensureBackend();
    expect(store.startFailure()).toBe("poimen could not be started");

    tauri.answer("ensure_backend", () => ({ state: "running", reason: null }));
    await store.ensureBackend();
    expect(store.disconnected()).toBe("poimen not reachable: connection refused");
  });
});

describe("SpacesStore and a crashed server", () => {
  let injector: ReturnType<typeof Injector.create>;
  let store: SpacesStore;
  const lost = () =>
    tauri.emit("backend", {
      kind: "poimen.disconnected",
      data: { reason: "gone" },
    });
  const connected = () => tauri.emit("backend", { kind: "poimen.connected", data: null });

  beforeEach(() => {
    vi.useFakeTimers();
    tauri.reset();
    injector = Injector.create({ providers: [TauriBridge, SpacesStore] });
    store = injector.get(SpacesStore);
  });

  afterEach(() => {
    injector.destroy();
    vi.useRealTimers();
  });

  it("counts no loss before the first connection of this run", async () => {
    tauri.answer("snapshot", () => {
      throw "connection refused";
    });
    await store.start();
    lost();
    expect(store.losses()).toBe(0);
    connected();
    lost();
    expect(store.losses()).toBe(1);
  });

  it("counts a loss after a snapshot was read, also without a connected event", async () => {
    tauri.answer("snapshot", () => snapshot(pane("w1:p1")));
    await store.start();
    lost();
    expect(store.losses()).toBe(1);
  });

  it("takes the server of a recovery without starting one", async () => {
    tauri.answer("snapshot", () => snapshot(pane("w1:p1")));
    await store.start();
    lost();
    tauri.invoke.mockClear();
    await store.recovered({ state: "started", reason: null });
    connected();
    expect(store.backend()?.state).toBe("started");
    expect(store.disconnected()).toBeNull();
    expect(tauri.calls("snapshot")).toHaveLength(1);
    expect(tauri.calls("ensure_backend")).toHaveLength(0);
  });

  it("shows why a recovery stopped until a server answers again", async () => {
    tauri.answer("snapshot", () => snapshot(pane("w1:p1")));
    await store.start();
    lost();
    store.recoveryStopped("it crashed twice");
    expect(store.disconnected()).toBe("poimen was not started: it crashed twice");
    connected();
    expect(store.startFailure()).toBeNull();
    lost();
    expect(store.disconnected()).toBe("poimen connection lost, reconnecting: gone");
  });
});
