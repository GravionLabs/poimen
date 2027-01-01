// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { App } from "./app";
import { Bridge, Machine, MachineData, NotificationPermission } from "./bridge";
import { Fleet } from "./machines/fleet";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

const STUDIO: Machine = {
  machineId: "66687aad",
  name: "Machine 66687aad",
  relayUrl: "wss://relay.example",
  lastSeen: null,
  status: { state: "connected", version: "0.68.3" },
  retryAt: null,
  connection: 1,
};

/** The core's connection to the machines as the views see it: it plays `space.list`,
 * `terminal.list` and status events, and holds what it sent before a view listened. */
class FakeConnection {
  sentBefore: MachineData[] = [];
  private received: ((data: MachineData) => void) | null = null;

  play(data: MachineData): void {
    if (this.received) this.received(data);
    else this.sentBefore.push(data);
  }

  listen(received: (data: MachineData) => void): Promise<() => void> {
    this.received = received;
    return Promise.resolve(() => (this.received = null));
  }
}

const spaces = (machineId: string, list: { id: string; name: string }[]): MachineData => ({
  machineId,
  kind: "answer",
  method: "space.list",
  result: { spaces: list, tabs: [] },
});
const terminals = (machineId: string, list: unknown[]): MachineData => ({
  machineId,
  kind: "answer",
  method: "terminal.list",
  result: { terminals: list },
});
const statusChanged = (machineId: string, data: Record<string, unknown>): MachineData => ({
  machineId,
  kind: "event",
  event: "agent.status_changed",
  data,
});
const shell = (id: string, spaceId: string, agent?: unknown) => ({
  id,
  space_id: spaceId,
  name: id,
  cwd: "/home/me",
  cols: 80,
  rows: 24,
  status: "running",
  ...(agent ? { agent } : {}),
});

async function setup(
  list: () => Promise<Machine[]>,
  connection = new FakeConnection(),
  permission: NotificationPermission = "granted",
) {
  let changed: () => void = () => undefined;
  const bridge = {
    listMachines: vi.fn(list),
    onMachinesChanged: vi.fn((callback: () => void) => {
      changed = callback;
      return Promise.resolve(() => undefined);
    }),
    onMachineData: vi.fn((received: (data: MachineData) => void) => connection.listen(received)),
    machineData: vi.fn(() => Promise.resolve(connection.sentBefore.splice(0))),
    notificationPermission: vi.fn((ask: boolean) =>
      Promise.resolve<NotificationPermission>(ask ? "granted" : permission),
    ),
    settings: vi.fn(() => Promise.resolve({ stayConnected: false, canStayConnected: false })),
    removeMachine: vi.fn((_machineId: string) => Promise.resolve()),
  };
  TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: bridge }] });
  const fixture = TestBed.createComponent(App);
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  fixture.detectChanges();
  await settle();
  return { el: fixture.nativeElement as HTMLElement, bridge, settle, changed: () => changed() };
}

describe("App", () => {
  it("names the next step when no machine is paired", async () => {
    const { el } = await setup(() => Promise.resolve([]));
    expect(el.querySelector(".empty")?.textContent).toContain("No machine is paired yet.");
    expect(el.querySelector(".pair")?.textContent).toContain("Pair with a machine");
  });

  it("lists the machines again when the core reports a change", async () => {
    const machines: Machine[] = [];
    const { el, changed, settle } = await setup(() => Promise.resolve([...machines]));
    machines.push(STUDIO);
    changed();
    await settle();
    expect(el.querySelector(".machine")?.textContent).toContain("Connected · poimen 0.68.3");
  });

  it("shows the pairing view and comes back to the list with Cancel", async () => {
    const { el, settle } = await setup(() => Promise.resolve([]));
    el.querySelector<HTMLButtonElement>(".pair")!.click();
    await settle();
    expect(el.querySelector("app-pairing-view")).not.toBeNull();
    const cancel = [...el.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === "Cancel",
    )!;
    cancel.click();
    await settle();
    expect(el.querySelector("app-pairing-view")).toBeNull();
  });

  it("asks to notify once a machine is paired, and not when the pairing is left", async () => {
    const machines: Machine[] = [STUDIO];
    const { el, bridge, settle } = await setup(
      () => Promise.resolve([...machines]),
      new FakeConnection(),
      "prompt",
    );
    expect(el.querySelector(".notify-hint")?.textContent).toContain("Allow notifications");
    const button = (text: string) =>
      [...el.querySelectorAll<HTMLButtonElement>("button")].find(
        (b) => b.textContent?.trim() === text,
      )!;
    button("Pair with a machine").click();
    await settle();
    button("Cancel").click();
    await settle();
    expect(bridge.notificationPermission).not.toHaveBeenCalledWith(true);

    button("Pair with a machine").click();
    await settle();
    machines.push({ ...STUDIO, machineId: "laptop", name: "Laptop" });
    button("Cancel").click();
    await settle();
    expect(bridge.notificationPermission).toHaveBeenCalledWith(true);
    expect(el.querySelector(".notify-hint")).toBeNull();
  });

  it("asks to notify from the hint on the list", async () => {
    const { el, bridge, settle } = await setup(
      () => Promise.resolve([STUDIO]),
      new FakeConnection(),
      "prompt",
    );
    el.querySelector<HTMLButtonElement>(".allow")!.click();
    await settle();
    expect(bridge.notificationPermission).toHaveBeenCalledWith(true);
    expect(el.querySelector(".notify-hint")).toBeNull();
  });

  it("shows no hint to notify without a machine, or once decided", async () => {
    const none = await setup(() => Promise.resolve([]), new FakeConnection(), "prompt");
    expect(none.el.querySelector(".notify-hint")).toBeNull();
    TestBed.resetTestingModule();
    const denied = await setup(() => Promise.resolve([STUDIO]), new FakeConnection(), "denied");
    expect(denied.el.querySelector(".notify-hint")).toBeNull();
  });

  it("opens the settings and comes back to the list", async () => {
    const { el, settle } = await setup(() => Promise.resolve([STUDIO]));
    el.querySelector<HTMLButtonElement>(".open-settings")!.click();
    await settle();
    expect(el.querySelector("app-settings-view")).not.toBeNull();
    el.querySelector<HTMLButtonElement>('button[aria-label="Back"]')!.click();
    await settle();
    expect(el.querySelector("app-settings-view")).toBeNull();
    expect(el.querySelector(".machine")).not.toBeNull();
  });

  it("renders each view in a mobile shell with one main and one heading", async () => {
    const { el, settle } = await setup(() => Promise.resolve([STUDIO]));
    const expectShell = (heading: string) => {
      expect(el.querySelectorAll("hx-mobile-shell")).toHaveLength(1);
      expect(el.querySelectorAll("main")).toHaveLength(1);
      expect([...el.querySelectorAll("h1")].map((h) => h.textContent?.trim())).toEqual([heading]);
      expect(el.querySelector("hx-bottom-bar, .hx-mobile-shell-menu")).toBeNull();
    };
    expectShell("Machines");
    el.querySelector<HTMLButtonElement>("header .open-settings")!.click();
    await settle();
    expectShell("Settings");
    el.querySelector<HTMLButtonElement>('header button[aria-label="Back"]')!.click();
    await settle();
    el.querySelector<HTMLButtonElement>(".pair")!.click();
    await settle();
    expectShell("Pair with a machine");
  });

  it("names the list of machines and each space as a group", async () => {
    const connection = new FakeConnection();
    const { el, settle } = await setup(() => Promise.resolve([STUDIO]), connection);
    connection.play(spaces(STUDIO.machineId, [{ id: "s1", name: "api" }]));
    connection.play(terminals(STUDIO.machineId, [shell("t1", "s1")]));
    await settle();
    expect(el.querySelector("hx-grouped-list")?.getAttribute("aria-label")).toBe("Paired machines");
    const group = el.querySelector('.space[role="group"]')!;
    const header = el.querySelector(`#${group.getAttribute("aria-labelledby")}`);
    expect(header?.textContent).toBe("api");
  });

  it("asks a machine again for approvals on its next connection, though only `connected` was seen", async () => {
    let machines: Machine[] = [STUDIO];
    const { changed, settle } = await setup(() => Promise.resolve(machines));
    const fleet = TestBed.inject(Fleet);
    fleet.refuseApprovals(STUDIO.machineId);
    changed();
    await settle();
    expect(fleet.approvalsOff(STUDIO.machineId)).toBe(true);
    // The app was in the background while the core reconnected: every list it reads is connected.
    machines = [{ ...STUDIO, connection: 2 }];
    changed();
    await settle();
    expect(fleet.approvalsOff(STUDIO.machineId)).toBe(false);
  });

  it("offers a retry when the list cannot be read", async () => {
    let fail = true;
    const { el, settle } = await setup(() =>
      fail ? Promise.reject(new Error("no core")) : Promise.resolve([STUDIO]),
    );
    expect(el.textContent).toContain("no core");
    fail = false;
    el.querySelector<HTMLButtonElement>(".retry")!.click();
    await settle();
    expect(el.querySelector(".machine")).not.toBeNull();
  });

  it.each([
    ["without a machine", []],
    ["with a machine", [STUDIO]],
  ])("shows a failed start in the machine list %s and retries it", async (_name, machines) => {
    const connection = new FakeConnection();
    const listen = vi.spyOn(connection, "listen");
    listen.mockRejectedValueOnce(new Error("not allowed"));
    const { el, settle } = await setup(() => Promise.resolve(machines), connection);
    expect(el.querySelector("app-machine-list .start-error")?.textContent).toContain(
      "Error: not allowed",
    );
    el.querySelector<HTMLButtonElement>(".retry-start")!.click();
    await settle();
    expect(el.querySelector(".start-error")).toBeNull();
    expect(listen).toHaveBeenCalledTimes(2);
  });

  it("shows the spaces of a machine with their agents and keeps the status live", async () => {
    const connection = new FakeConnection();
    // The first lists arrive before the view listens.
    connection.play(spaces(STUDIO.machineId, [{ id: "s1", name: "api" }]));
    connection.play(
      terminals(STUDIO.machineId, [
        shell("t1", "s1", { status: "working", agent: "claude" }),
        shell("t2", "s1"),
      ]),
    );
    const { el, settle } = await setup(() => Promise.resolve([STUDIO]), connection);
    await settle();
    const rows = () =>
      [...el.querySelectorAll(".terminal")].map((r) =>
        [".terminal-name", "hx-tag", ".message"]
          .map((part) => r.querySelector(part)?.textContent?.trim())
          .filter(Boolean)
          .join(" "),
      );
    expect(el.querySelector(".space-name")?.textContent).toBe("api");
    expect(rows()).toEqual(["t1 Working", "t2 Shell"]);

    connection.play(
      statusChanged(STUDIO.machineId, {
        terminal_id: "t1",
        status: "blocked",
        agent: "claude",
        message: "Claude needs your permission to use Bash",
      }),
    );
    await settle();
    expect(rows()).toEqual(["t1 Blocked Claude needs your permission to use Bash", "t2 Shell"]);

    connection.play(statusChanged(STUDIO.machineId, { terminal_id: "t1", status: "gone" }));
    await settle();
    expect(rows()).toEqual(["t1 Shell", "t2 Shell"]);
  });

  it("lists blocked agents first", async () => {
    const connection = new FakeConnection();
    const { el, settle } = await setup(() => Promise.resolve([STUDIO]), connection);
    connection.play(
      spaces(STUDIO.machineId, [
        { id: "s1", name: "web" },
        { id: "s2", name: "api" },
      ]),
    );
    connection.play(
      terminals(STUDIO.machineId, [
        shell("t1", "s1", { status: "working" }),
        shell("t2", "s2", { status: "done" }),
        shell("t3", "s2", { status: "working" }),
      ]),
    );
    await settle();
    const names = () => [...el.querySelectorAll(".space-name")].map((n) => n.textContent);
    expect(names()).toEqual(["web", "api"]);

    connection.play(statusChanged(STUDIO.machineId, { terminal_id: "t3", status: "blocked" }));
    await settle();
    expect(names()).toEqual(["api", "web"]);
    const first = el.querySelector(".space .terminal");
    expect(first?.textContent).toContain("t3");
    expect(first?.textContent).toContain("Blocked");
  });

  it("keeps an unreachable machine with its last known spaces, marked", async () => {
    const connection = new FakeConnection();
    const machines: Machine[] = [STUDIO];
    const { el, changed, settle } = await setup(() => Promise.resolve([...machines]), connection);
    connection.play(spaces(STUDIO.machineId, [{ id: "s1", name: "api" }]));
    connection.play(terminals(STUDIO.machineId, [shell("t1", "s1", { status: "blocked" })]));
    machines[0] = {
      ...STUDIO,
      lastSeen: Date.now() - 2 * 60_000,
      status: { state: "waiting", error: "the connection ended", retryInMs: 2000 },
    };
    changed();
    await settle();
    const machine = el.querySelector(".machine")!;
    expect(machine.querySelector("hx-tag")?.textContent).toContain("Unreachable");
    expect(machine.querySelector(".seen")?.textContent).toContain("Last seen 2 min ago");
    expect(machine.querySelector(".stale")).not.toBeNull();
    expect(machine.querySelector(".space-name")?.textContent).toBe("api");
  });

  it("shows a loading state until both lists arrived, then names the next step without spaces", async () => {
    const connection = new FakeConnection();
    const { el, settle } = await setup(() => Promise.resolve([STUDIO]), connection);
    expect(el.querySelector(".loading")).not.toBeNull();
    connection.play(spaces(STUDIO.machineId, []));
    await settle();
    expect(el.querySelector(".loading")).not.toBeNull();
    connection.play(terminals(STUDIO.machineId, []));
    await settle();
    expect(el.querySelector(".loading")).toBeNull();
    expect(el.querySelector(".machine .empty")?.textContent).toContain(
      "No space is open on this machine.",
    );
  });

  const dialog = () => document.querySelector<HTMLElement>('[role="alertdialog"]');
  const answer = (label: string) =>
    [...dialog()!.querySelectorAll<HTMLButtonElement>("button")]
      .find((b) => b.textContent?.trim() === label)!
      .click();

  async function askToRemove(machines: Machine[]) {
    const view = await setup(() => Promise.resolve([...machines]));
    view.el.querySelector<HTMLButtonElement>(".remove")!.click();
    await view.settle();
    return view;
  }

  it("removes a machine only once confirmed, with Cancel focused, and says to revoke it", async () => {
    const machines = [STUDIO];
    const { el, bridge, settle } = await askToRemove(machines);
    expect(dialog()?.textContent).toContain(
      "Remove Machine 66687aad? Using it again needs a new pairing.",
    );
    await vi.waitFor(() => expect(document.activeElement?.textContent?.trim()).toBe("Cancel"));
    answer("Cancel");
    await settle();
    expect(bridge.removeMachine).not.toHaveBeenCalled();
    expect(el.querySelector(".removed")).toBeNull();

    bridge.removeMachine.mockImplementationOnce(() => {
      machines.length = 0;
      return Promise.resolve();
    });
    el.querySelector<HTMLButtonElement>(".remove")!.click();
    await settle();
    answer("Remove");
    await vi.waitFor(async () => {
      await settle();
      expect(el.querySelector(".machine")).toBeNull();
    });
    expect(bridge.removeMachine).toHaveBeenCalledExactlyOnceWith(STUDIO.machineId);
    const notice = el.querySelector(".removed")?.textContent?.replace(/\s+/g, " ");
    expect(notice).toContain("still lists this phone: revoke it there");
    expect(notice).toContain("Settings > Backend > Phones");
    expect(notice).toContain("poimen devices revoke");
    expect(el.querySelector(".empty")).not.toBeNull();

    el.querySelector<HTMLButtonElement>(".pair")!.click();
    await settle();
    [...el.querySelectorAll<HTMLButtonElement>("button")]
      .find((b) => b.textContent?.trim() === "Cancel")!
      .click();
    await settle();
    expect(el.querySelector(".removed")).toBeNull();
  });

  it("keeps the machine and shows the error when the removal fails", async () => {
    const { el, bridge, settle } = await askToRemove([STUDIO]);
    bridge.removeMachine.mockRejectedValueOnce("the machine could not be removed: disk full");
    answer("Remove");
    await vi.waitFor(async () => {
      await settle();
      expect(el.querySelector(".remove-error")?.textContent).toContain("disk full");
    });
    expect(el.querySelector(".machine")).not.toBeNull();
    expect(el.querySelector(".removed")).toBeNull();
  });
});
