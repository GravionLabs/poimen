// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { Component, Input, signal } from "@angular/core";
import { DeferBlockState, TestBed, getTestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { FlowView } from "../bottom-panel/flow-view";
import type { RunFlowInput } from "../bottom-panel/run-events";
import { Machines } from "../core/machines";
import type { Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { Subagents } from "../core/transcripts";
import { Deliver } from "../deliver/deliver";
import { parseStatus, type DeliverCard } from "../deliver/deliver-status";
import { FlowTab } from "./flow-tab";

/** Records what the tab binds, in place of the canvas. */
@Component({ selector: "app-flow-view", template: "" })
class FlowViewStub {
  // Decorator inputs: the specs run without the signal-input transform.
  @Input() now = 0;
  @Input() run: RunFlowInput | null = null;
}

const card = (terminal: string): DeliverCard => {
  const status = parseStatus({
    v: 1,
    run: "a",
    status: "running",
    tasks: [],
    finished: {},
    attentions: [],
    needsYou: false,
    links: [],
    updated: new Date().toISOString(),
    tone: "neutral",
    host: { "poimen.terminal": terminal },
    events: [{ type: "run.started", tone: "neutral", ts: new Date().toISOString() }],
  });
  if (typeof status === "string") throw new Error(status);
  return { root: "/repo", run: "a", state: { kind: "ok", status } };
};

describe("FlowTab", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  /** A tab bound to the pane `w1:p1`; no session is followed yet (between two workers). */
  function render(cards: DeliverCard[]) {
    const active: Terminal = {
      terminal_id: "w1:p1",
      tab_id: "w1:t1",
      space_id: "w1",
      agent_status: "working",
      cwd: "/repo",
      hook_agent: "claude",
    };
    const subagents = { supported: signal(false), follow: () => Promise.resolve() };
    TestBed.resetTestingModule();
    TestBed.overrideComponent(FlowTab, {
      remove: { imports: [FlowView], providers: [Subagents] },
      add: { imports: [FlowViewStub], providers: [{ provide: Subagents, useValue: subagents }] },
    });
    TestBed.overrideComponent(FlowTab, {
      set: {
        templateUrl: undefined,
        template: readFileSync("src/app/flow-tab/flow-tab.html", "utf8"),
      },
    });
    TestBed.configureTestingModule({
      providers: [
        { provide: Deliver, useValue: { cards: signal(cards), tokensOf: signal(() => null) } },
        { provide: Machines, useValue: { blockedReason: () => null } },
        { provide: SpacesStore, useValue: { panes: signal(new Map([["w1:p1", active]])) } },
      ],
    });
    const fixture = TestBed.createComponent(FlowTab);
    // Set where the component reads it: the specs run without the signal-input transform.
    Object.defineProperty(fixture.componentInstance, "paneId", { value: () => "w1:p1" });
    fixture.detectChanges();
    return fixture;
  }

  const empty = (fixture: ReturnType<typeof render>) =>
    (fixture.nativeElement as HTMLElement).querySelector(".empty")?.textContent?.trim();

  it("draws the run of its terminal between two sessions, without an empty text", async () => {
    const fixture = render([card("w1:p1")]);
    expect(empty(fixture)).toBeUndefined();
    const [block] = await fixture.getDeferBlocks();
    await block!.render(DeferBlockState.Complete);
    const view = fixture.debugElement.query(By.directive(FlowViewStub));
    expect((view.componentInstance as FlowViewStub).run?.status.run).toBe("a");
  });

  it("keeps the agent's empty text without an own run", () => {
    const fixture = render([card("w1:p2")]);
    expect(empty(fixture)).toBe("Waiting for the agent to report its session.");
  });
});
