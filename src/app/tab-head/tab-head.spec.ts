// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { By } from "@angular/platform-browser";
import { type ComponentFixture, TestBed, getTestBed } from "@angular/core/testing";
import { HxTooltip } from "@gravionlabs/helix-ui";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { PullWatch } from "../core/pull-watch";
import type { Terminal } from "../core/snapshot";
import { inlineTabHead } from "./tab-head.mock";
import { TabHead } from "./tab-head";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

let last: ComponentFixture<TabHead>;
function tooltip(): string | null | undefined {
  return last.debugElement.query(By.directive(HxTooltip)).injector.get(HxTooltip).text();
}

function render(pane: Partial<Terminal>, readOnly = false): HTMLElement {
  TestBed.resetTestingModule();
  inlineTabHead();
  const fixture = TestBed.createComponent(TabHead);
  fixture.componentInstance.pane = { terminal_id: "p1", ...pane } as Terminal;
  fixture.componentInstance.icon = "terminal";
  fixture.componentInstance.readOnly = readOnly;
  fixture.detectChanges();
  last = fixture;
  return fixture.nativeElement as HTMLElement;
}

describe("tab header model tier (#1397)", () => {
  const agent = { hook_agent: "claude", agent_status: "idle" as const };

  it("shows the bars and the full tooltip of an agent with a model", () => {
    const el = render({ ...agent, model: "claude-sonnet-5-5" }, true);
    const bars = el.querySelector("app-model-bars")!;
    expect(tooltip()).toBe("Claude Code · Sonnet 5.5 · medium · Read-only");
    expect(bars.querySelectorAll("rect[fill='currentColor']").length).toBe(2);
    expect(bars.querySelectorAll("rect").length).toBe(3);
    expect(
      el.querySelector("app-icon[role=img]:not(.spinner):not(.lock)")!.getAttribute("aria-label"),
    ).toContain("Sonnet 5.5 · medium");
  });

  it("shows no bars without a model, with an unknown one, or for a shell", () => {
    expect(render(agent).querySelector("app-model-bars")).toBeNull();
    expect(render({ ...agent, model: "gpt-5" }).querySelector("app-model-bars")).toBeNull();
    expect(render({ model: "claude-opus-5-5" }).querySelector("app-model-bars")).toBeNull();
  });
});

describe("tab header state (#1505)", () => {
  it("spins in place of the dot while the agent works", () => {
    const el = render({ agent_status: "working" });
    const spinner = el.querySelector("app-icon.spinner")!;
    expect(spinner.querySelector("svg.spin")).not.toBeNull();
    expect(spinner.getAttribute("role")).toBe("img");
    expect(spinner.getAttribute("aria-label")).toBe("Status: working");
    expect(spinner.classList.contains("silent")).toBe(false);
    expect(el.querySelector(".dot")).toBeNull();
  });

  it("marks the spinner of a silent agent and says so", () => {
    const el = render({ agent_status: "working", agent_silent_since: 1 });
    const spinner = el.querySelector("app-icon.spinner.silent")!;
    expect(spinner.getAttribute("aria-label")).toBe("Status: working, silent");
    expect(el.querySelector(".dot")).toBeNull();
  });

  it("keeps the warning dot for done with a warning", () => {
    const el = render({ agent_status: "done", agent_tone: "warning" });
    const dot = el.querySelector(".dot.status-done.warning")!;
    expect(dot.getAttribute("aria-label")).toBe("Status: done: warning");
    expect(el.querySelector(".spinner")).toBeNull();
  });

  it("names the verify of a done agent and takes the warning form when it failed", () => {
    const passed = render({ agent_status: "done", verify: { status: "passed" } });
    const dot = passed.querySelector(".dot.status-done:not(.warning)")!;
    expect(dot.getAttribute("aria-label")).toBe("Status: done, verify passed");
    const failed = render({ agent_status: "done", verify: { status: "timed_out" } });
    const warned = failed.querySelector(".dot.status-done.warning")!;
    expect(warned.getAttribute("aria-label")).toBe("Status: done, verify timed out");
  });

  it.each(["idle", "blocked", "done", "error", "unknown"] as const)(
    "keeps the dot for %s",
    (status) => {
      const el = render({ agent_status: status });
      const dot = el.querySelector(`.dot.status-${status}`)!;
      expect(dot.getAttribute("aria-label")).toBe(`Status: ${status}`);
      expect(dot.classList.contains("warning")).toBe(false);
      expect(el.querySelector(".spinner")).toBeNull();
    },
  );

  it("marks a terminal whose finished worktree stays with the reason (#1556)", () => {
    expect(render({ agent_status: "done" }).querySelector(".kept")).toBeNull();
    const el = render({
      agent_status: "done",
      tokens: { worktree_kept: "2 commit(s) are on no remote branch" },
    });
    expect(el.querySelector(".kept")?.getAttribute("aria-label")).toBe(
      "Worktree kept: 2 commit(s) are on no remote branch",
    );
  });

  it("shows the kind icon, and the lock only when read-only", () => {
    expect(render({ agent_status: "idle" }).querySelector(".lock")).toBeNull();
    const el = render({ agent_status: "idle" }, true);
    expect(el.querySelector(".lock")).not.toBeNull();
    expect(el.querySelector('app-icon[aria-label="Terminal · Read-only"]')).not.toBeNull();
  });

  // jsdom applies no stylesheet: the look and the width are checked in the sources.
  it("takes the room of the dot, in the working color, and the silent arc stands still", () => {
    const css = readFileSync("src/styles.css", "utf8");
    const rule = (selector: RegExp) => selector.exec(css)?.[1] ?? "";
    const spinner = rule(/app-tab-head \.spinner \{([^}]*)\}/);
    expect(spinner).toContain("var(--status-working)");
    // 12px loader minus 2px on each side is the 8px of the dot.
    expect(spinner).toContain("calc(var(--h-space-1) * -0.5)");
    const silent = rule(/app-tab-head \.spinner\.silent svg \{([^}]*)\}/);
    expect(silent).toContain("stroke-dasharray");
    expect(silent).toContain("animation: none");
  });
});

describe("tab header watched pull request (#2583)", () => {
  function tab(terminalId: string): HTMLElement {
    TestBed.resetTestingModule();
    const watch = {
      number: 12,
      terminal_id: "p1",
      error: "gh is not installed",
    };
    TestBed.configureTestingModule({
      providers: [
        {
          provide: PullWatch,
          useValue: {
            ofTerminal: (id: string) => (id === "p1" ? watch : undefined),
          },
        },
      ],
    });
    inlineTabHead();
    const fixture = TestBed.createComponent(TabHead);
    fixture.componentInstance.pane = { terminal_id: terminalId } as Terminal;
    fixture.componentInstance.icon = "terminal";
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  it("marks the tab of the terminal the server names, with the reason", () => {
    expect(
      tab("p1").querySelector("app-pull-watch-mark app-icon")!.getAttribute("aria-label"),
    ).toBe("Watching pull request #12: The watch does nothing now: gh is not installed.");
  });

  it("marks no other tab", () => {
    expect(tab("p2").querySelector("app-pull-watch-mark app-icon")).toBeNull();
  });
});
