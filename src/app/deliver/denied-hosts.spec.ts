// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import type { Terminal } from "../core/snapshot";
import table from "../../../scripts/srt/host-entries.json";
import { DeniedHosts, canBeAllowed, deniedOf } from "./denied-hosts";
import { Deliver } from "./deliver";
import { parseStatus } from "./deliver-status";
import { eventRows } from "./run-wire";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const rows = eventRows([
  { type: "run.started" },
  {
    type: "sandbox.denied",
    denied: { host: "git.corp", port: 443, profile: "worktree" },
  },
  {
    type: "sandbox.denied",
    denied: { host: "git.corp", port: 443, profile: "worktree" },
  },
  {
    type: "sandbox.denied",
    denied: { host: "x.test", port: 80, profile: "offline" },
  },
  { type: "sandbox.denied", denied: { host: "no-port" } },
]);

describe("DeniedHosts", () => {
  beforeEach(() => tauri.reset());

  async function render(machine?: string) {
    const fixture = TestBed.createComponent(DeniedHosts);
    fixture.componentInstance.events = rows;
    fixture.componentInstance.machine = machine;
    fixture.detectChanges();
    await fixture.whenStable();
    const el = fixture.nativeElement as HTMLElement;
    const all = (id: string) => [...el.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
    return { fixture, el, all };
  }

  it("lists each host once and offers to allow it in worktree only", async () => {
    expect(deniedOf(rows).map((d) => d.host)).toEqual(["git.corp", "x.test"]);
    const { el, all } = await render();
    expect(el.querySelectorAll("li")).toHaveLength(2);
    expect(all("allow-host")).toHaveLength(1);
  });

  it("does not offer to allow a host the list would refuse", async () => {
    const refused = ["127.0.0.1", "::1", "localhost", "nexus"];
    const fixture = TestBed.createComponent(DeniedHosts);
    fixture.componentInstance.events = eventRows(
      refused.map((host) => ({
        type: "sandbox.denied",
        denied: { host, port: 443, profile: "worktree" },
      })),
    );
    fixture.detectChanges();
    await fixture.whenStable();
    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelectorAll('[data-testid="not-allowable"]')).toHaveLength(refused.length);
    expect(el.querySelector('[data-testid="allow-host"]')).toBeNull();
  });

  it("judges a plain host as the shared table of entries does", () => {
    for (const [entry, canonical] of table.valid) {
      if (entry === canonical && !/[*:]/.test(entry!)) expect(canBeAllowed(entry!)).toBe(true);
    }
    for (const entry of table.invalid) expect(canBeAllowed(entry), entry).toBe(false);
  });

  it("adds the host on the machine of the run", async () => {
    tauri.answer("sandbox_allow_host", () => null);
    const { fixture, all } = await render("box");
    all("allow-host")[0]!.click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(tauri.invoke).toHaveBeenCalledWith("sandbox_allow_host", {
      host: "git.corp",
      machine: "box",
    });
    expect(all("allowed")).toHaveLength(1);
    expect(all("allow-host")).toHaveLength(0);
  });

  it("says why a host was not added", async () => {
    tauri.answer("sandbox_allow_host", () => {
      throw new Error("box is not connected");
    });
    const { fixture, all } = await render("box");
    all("allow-host")[0]!.click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(all("allow-error")[0]!.textContent).toContain("box is not connected");
    expect(all("allow-host")).toHaveLength(1);
  });

  it("shows a pane the hosts of its own sandbox run, on its machine", async () => {
    const run = (sandbox: string, host: string) => ({
      root: "/src/api",
      run: sandbox,
      state: {
        kind: "ok",
        status: parseStatus({
          v: 1,
          run: sandbox,
          status: "running",
          tasks: [],
          finished: { succeeded: [], failed: [], cancelled: [], skipped: [] },
          attentions: [],
          links: [],
          gaps: [],
          lastSeq: 2,
          updated: "2026-12-18T10:00:00.000Z",
          tone: "neutral",
          host: { "poimen.sandbox": sandbox },
          events: [
            {
              type: "sandbox.denied",
              denied: { host, port: 443, profile: "worktree" },
            },
          ],
        }),
      },
    });
    TestBed.resetTestingModule();
    const cards = [run("t1", "mine.test"), run("t2", "other.test")];
    TestBed.overrideProvider(Deliver, { useValue: { cards: () => cards } });
    const fixture = TestBed.createComponent(DeniedHosts);
    fixture.componentInstance.pane = {
      terminal_id: "t1",
      cwd: "/src/api",
    } as Terminal;
    fixture.detectChanges();
    await fixture.whenStable();
    const text = (fixture.nativeElement as HTMLElement).textContent;
    expect(text).toContain("mine.test:443");
    expect(text).not.toContain("other.test");
  });
});
