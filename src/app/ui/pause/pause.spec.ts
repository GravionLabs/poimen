// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { ClaudeLimits } from "../../core/claude-limits";
import { SpaceActions } from "../../core/space-actions";
import type { Terminal } from "../../core/snapshot";
import { inlineTabHead } from "../../tab-head/tab-head.mock";
import { TabHead } from "../../tab-head/tab-head";
import { PauseBanner } from "./pause-banner";
import { inlinePauseBanner } from "./pause.mock";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

const TEXT = "paused until 09:50 (Claude 5h 92 %)";
const pane = {
  terminal_id: "t1",
  agent_status: "working",
  paused: { window: "five_hour" },
} as unknown as Terminal;

function configure(release = vi.fn(async () => {})) {
  const fail = vi.fn();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: ClaudeLimits,
        useValue: { pausedText: (p: Terminal) => (p.paused ? TEXT : undefined), release },
      },
      { provide: SpaceActions, useValue: { fail } },
    ],
  });
  return { release, fail };
}

function banner() {
  inlinePauseBanner();
  const fixture = TestBed.createComponent(PauseBanner);
  fixture.componentInstance.pane = pane;
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return { fixture, el, button: el.querySelector("button")! };
}

describe("pause banner (#1512)", () => {
  it("says why and until when, and releases the terminal once", async () => {
    const { release, fail } = configure();
    const { fixture, el, button } = banner();
    expect(el.querySelector("hx-message")!.getAttribute("role")).toBe("status");
    expect(el.querySelector("hx-message .text")!.textContent!.trim()).toBe(
      `Agent ${TEXT}. After Continue it is not held again until the limit resets.`,
    );
    expect(button.textContent!.trim()).toBe("Continue");
    button.click();
    fixture.detectChanges();
    await fixture.whenStable();
    expect(release).toHaveBeenCalledExactlyOnceWith("t1");
    expect(button.disabled).toBe(true);
    expect(fail).not.toHaveBeenCalled();
  });

  it("reports a release that failed and can be tried again", async () => {
    const { fail } = configure(
      vi.fn(async () => {
        throw "unknown_method";
      }),
    );
    const { fixture, button } = banner();
    button.click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(fail).toHaveBeenCalledWith("The agent could not be continued: unknown_method");
    expect(button.disabled).toBe(false);
  });
});

describe("tab header of a paused agent (#1512)", () => {
  function head(value: Terminal) {
    configure();
    inlineTabHead();
    const fixture = TestBed.createComponent(TabHead);
    fixture.componentInstance.pane = value;
    fixture.componentInstance.icon = "terminal";
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  it("shows the pause with its reason instead of the spinner", () => {
    const el = head(pane);
    expect(el.querySelector("app-pause-icon app-icon")!.getAttribute("aria-label")).toBe(TEXT);
    expect(el.querySelector(".spinner")).toBeNull();
  });

  it("spins again without the mark", () => {
    const el = head({ ...pane, paused: undefined });
    expect(el.querySelector("app-pause-icon")).toBeNull();
    expect(el.querySelector(".spinner")).not.toBeNull();
  });
});
