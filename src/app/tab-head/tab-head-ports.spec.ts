// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { Terminal } from "../core/snapshot";
import { TauriBridge } from "../core/tauri";
import { inlineTabHead } from "./tab-head.mock";
import { TabHead } from "./tab-head";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

function render(pane: Partial<Terminal>) {
  TestBed.resetTestingModule();
  const openUrl = vi.fn(async () => undefined);
  TestBed.configureTestingModule({
    providers: [{ provide: TauriBridge, useValue: { openUrl } }],
  });
  inlineTabHead();
  const fixture = TestBed.createComponent(TabHead);
  fixture.componentInstance.pane = { terminal_id: "p1", ...pane } as Terminal;
  fixture.componentInstance.icon = "terminal";
  fixture.detectChanges();
  return { el: fixture.nativeElement as HTMLElement, openUrl };
}

describe("tab ports (#1376)", () => {
  it("shows a tag and opens a local port in the system browser", () => {
    const { el, openUrl } = render({ listening_ports: [3000] });
    expect(el.querySelector("hx-tag.port")?.textContent).toContain(":3000");
    el.querySelector<HTMLButtonElement>("button.open-port")!.click();
    expect(openUrl).toHaveBeenCalledWith("http://localhost:3000");
  });

  it("marks a remote port and offers no link", () => {
    const { el } = render({ listening_ports: [8080], machine: "build" });
    expect(el.querySelector("hx-tag.port")?.textContent).toContain(":8080 on build");
    expect(el.querySelector("button.open-port")).toBeNull();
  });

  it("shows nothing without ports", () => {
    const { el } = render({});
    expect(el.querySelector("hx-tag")).toBeNull();
  });
});
