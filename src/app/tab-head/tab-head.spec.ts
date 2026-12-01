// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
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

function render(pane: Partial<Terminal>, readOnly = false): HTMLElement {
  TestBed.resetTestingModule();
  inlineTabHead();
  const fixture = TestBed.createComponent(TabHead);
  fixture.componentInstance.pane = { terminal_id: "p1", ...pane } as Terminal;
  fixture.componentInstance.icon = "terminal";
  fixture.componentInstance.readOnly = readOnly;
  fixture.detectChanges();
  return fixture.nativeElement as HTMLElement;
}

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
