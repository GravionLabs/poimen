// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import type { AgentStatus, Snapshot, Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { AgentBoard } from "./agent-board";

const pane = (id: string, status: AgentStatus, extra: Partial<Terminal> = {}): Terminal =>
  ({
    terminal_id: id,
    tab_id: "tab1",
    space_id: "s1",
    hook_agent: "claude",
    agent_status: status,
    label: id,
    ...extra,
  }) as Terminal;

const snapshotOf = (...terminals: Terminal[]): Snapshot => ({
  spaces: [{ space_id: "s1", label: "api", number: 1, agent_status: "idle" }],
  tabs: [{ tab_id: "tab1", space_id: "s1", label: "tab", number: 1, agent_status: "idle" }],
  terminals,
});

describe("AgentBoard", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  const setup = (snapshot: Snapshot) => {
    TestBed.resetTestingModule();
    const all = signal(snapshot);
    TestBed.configureTestingModule({
      providers: [{ provide: SpacesStore, useValue: { all } }],
    });
    TestBed.overrideComponent(AgentBoard, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/agent-board/agent-board.html", "utf8"),
      },
    });
    const fixture = TestBed.createComponent(AgentBoard);
    const chosen: string[] = [];
    fixture.componentInstance.paneChosen.subscribe((id) => chosen.push(id));
    const el = fixture.nativeElement as HTMLElement;
    const lane = (name: string) => el.querySelector<HTMLElement>(`.lane-${name}`)!;
    const names = (name: string) =>
      [...lane(name).querySelectorAll(".card-title")].map((n) => n.textContent?.trim());
    return { fixture, all, el, lane, names, chosen };
  };

  it("shows the four lanes with a hint in each empty one", async () => {
    const { fixture, el, lane } = setup(snapshotOf());
    await fixture.whenStable();
    expect([...el.querySelectorAll(".lane-title")].map((t) => t.textContent)).toEqual([
      "Needs you",
      "Working",
      "Done",
      "Idle",
    ]);
    for (const name of ["needs", "working", "done", "idle"]) {
      expect(lane(name).querySelector(".hint")?.textContent?.trim()).toBeTruthy();
      expect(lane(name).querySelector(".lane-count")?.textContent?.trim()).toBe("0");
    }
  });

  it("puts each agent in the lane of its status and counts them", async () => {
    const { fixture, lane, names } = setup(
      snapshotOf(
        pane("blocked", "blocked", { agent_message: "Allow Bash?" }),
        pane("run", "working"),
        pane("fresh", "done", { agent_status_since: 100 }),
        pane("looked", "done", { agent_status_since: 100, agent_seen_at: 200 }),
        pane("quiet", "idle"),
      ),
    );
    await fixture.whenStable();
    expect(names("needs")).toEqual(["blocked"]);
    expect(names("working")).toEqual(["run"]);
    expect(names("done")).toEqual(["fresh"]);
    expect(names("idle")).toEqual(["looked", "quiet"]);
    expect(lane("needs").textContent).toContain("Allow Bash?");
    expect(lane("idle").querySelector(".lane-count")?.textContent?.trim()).toBe("2");
    expect(lane("needs").querySelector(".hint")).toBeNull();
  });

  it("leaves shells out and sorts a lane newest entry first", async () => {
    const { fixture, names } = setup(
      snapshotOf(
        pane("old", "working", { agent_status_since: 100 }),
        pane("new", "working", { agent_status_since: 300 }),
        pane("shell", "working", { hook_agent: undefined, agent_status_since: 900 }),
      ),
    );
    await fixture.whenStable();
    expect(names("working")).toEqual(["new", "old"]);
  });

  it("moves a done card to Idle when the snapshot carries the acknowledgement", async () => {
    const { fixture, all, names } = setup(
      snapshotOf(pane("a", "done", { agent_status_since: 100 })),
    );
    await fixture.whenStable();
    expect(names("done")).toEqual(["a"]);
    all.set(snapshotOf(pane("a", "done", { agent_status_since: 100, agent_seen_at: 150 })));
    await fixture.whenStable();
    expect(names("done")).toEqual([]);
    expect(names("idle")).toEqual(["a"]);
  });

  it("chooses the pane of a clicked card", async () => {
    const { fixture, el, chosen } = setup(snapshotOf(pane("a", "working")));
    await fixture.whenStable();
    el.querySelector<HTMLButtonElement>(".card")!.click();
    expect(chosen).toEqual(["a"]);
  });
});
