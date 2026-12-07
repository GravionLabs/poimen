// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { tabMarks } from "../core/agent-priority";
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

function render(pane: Partial<Terminal>): HTMLElement {
  TestBed.resetTestingModule();
  inlineTabHead();
  const fixture = TestBed.createComponent(TabHead);
  fixture.componentInstance.pane = { terminal_id: "p1", ...pane } as Terminal;
  fixture.componentInstance.icon = "terminal";
  fixture.detectChanges();
  return fixture.nativeElement as HTMLElement;
}

describe("tab header machine and ports (#1801)", () => {
  it("shows no remote mark and no port tag on a local tab", () => {
    const el = render({});
    expect(el.querySelector("app-icon.remote")).toBeNull();
    expect(el.querySelector("hx-tag")).toBeNull();
  });

  it("names the machine once, by the remote icon", () => {
    const el = render({ machine: "ergon" });
    const marks = el.querySelectorAll("app-icon.remote");
    expect(marks).toHaveLength(1);
    expect(marks[0].getAttribute("aria-label")).toBe("ergon");
    expect(el.textContent).not.toContain("ergon");
    expect(el.querySelector("hx-tag")).toBeNull();
  });

  it("shows no port tag for a local or a remote port; the tooltip keeps the port", () => {
    const local = render({ listening_ports: [3000] });
    expect(local.querySelector("hx-tag")).toBeNull();
    expect(local.querySelector("button.open-port")).toBeNull();

    const pane = { listening_ports: [34431], machine: "ergon" } as Terminal;
    const remote = render(pane);
    expect(remote.querySelector("hx-tag")).toBeNull();
    expect(remote.querySelectorAll("app-icon.remote")).toHaveLength(1);
    expect(tabMarks("ergon: poimen", pane, 0)).toContain("34431 (remote)");
  });
});
