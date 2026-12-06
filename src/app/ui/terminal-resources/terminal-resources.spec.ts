// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { TauriBridge } from "../../core/tauri";
import type { TerminalProcess, TerminalResourcesResult } from "../../core/terminal-resources";
import { inlineTerminalResources } from "./terminal-resources.mock";
import { TerminalResources } from "./terminal-resources";

const MB = 1024 * 1024;

const proc = (pid: number, command: string, mb: number, cpu: number): TerminalProcess => ({
  pid,
  ppid: 1,
  command,
  memory_bytes: mb * MB,
  memory_kind: "pss",
  cpu_percent: cpu,
});

const peak = (at_ms: number, processes: TerminalProcess[]) => ({
  at_ms,
  memory_bytes: 800 * MB,
  memory_kind: "pss" as const,
  cpu_percent: 40,
  processes,
});

const resources = (over: Partial<TerminalResourcesResult> = {}): TerminalResourcesResult => ({
  interval_ms: 10000,
  capacity: 60,
  samples: [],
  memory_peak: null,
  cpu_peak: null,
  ...over,
});

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

async function setup(answers: Record<string, unknown>, terminalId = "t1") {
  TestBed.resetTestingModule();
  const invoke = vi.fn(async (command: string) => {
    const answer = answers[command];
    if (answer instanceof Error) throw answer;
    return answer;
  });
  TestBed.configureTestingModule({ providers: [{ provide: TauriBridge, useValue: { invoke } }] });
  inlineTerminalResources();
  const fixture = TestBed.createComponent(TerminalResources);
  fixture.componentRef.setInput("terminalId", terminalId);
  fixture.componentRef.setInput("label", "claude");
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const open = async () => {
    el.querySelector<HTMLButtonElement>("button.pane-resources")?.click();
    await fixture.whenStable();
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  return { fixture, invoke, el, open };
}

const overlay = () => document.body.textContent ?? "";

describe("the resources of a terminal row (#1611)", () => {
  it("is an icon button named after the row (#1792)", async () => {
    const { el } = await setup({});
    const button = el.querySelector<HTMLButtonElement>("button.pane-resources")!;
    expect(button.getAttribute("aria-label")).toBe("Processes of claude");
    expect(button.querySelector("app-icon")).not.toBeNull();
    expect(button.textContent?.trim()).toBe("");
  });

  it("lists the processes and the last peaks of a local terminal on open", async () => {
    const { invoke, open } = await setup({
      terminal_processes: [proc(10, "claude", 300, 12.5), proc(11, "node", 40, 0)],
      terminal_resources: resources({
        memory_peak: peak(Date.UTC(2026, 11, 5, 10, 30, 0), [proc(10, "claude", 700, 30)]),
        cpu_peak: peak(Date.UTC(2026, 11, 5, 10, 31, 0), [proc(12, "tsc", 90, 99)]),
      }),
    });
    expect(invoke).not.toHaveBeenCalled();
    await open();
    expect(invoke).toHaveBeenCalledWith("terminal_processes", { terminalId: "t1" });
    expect(invoke).toHaveBeenCalledWith("terminal_resources", { terminalId: "t1" });
    const text = overlay();
    expect(text).toContain("claude");
    expect(text).toContain("300 MB PSS");
    expect(text).toContain("13%");
    expect(text).toContain("Memory peak: 800 MB PSS");
    expect(text).toContain("CPU peak: 40%");
    expect(text).toContain("tsc");
    expect(text).toContain("700 MB PSS");
  });

  it("sends the qualified id of a remote terminal", async () => {
    const { invoke, open } = await setup(
      { terminal_processes: [proc(10, "zsh", 5, 0)], terminal_resources: resources() },
      "box::t9",
    );
    await open();
    expect(invoke).toHaveBeenCalledWith("terminal_processes", { terminalId: "box::t9" });
    expect(invoke).toHaveBeenCalledWith("terminal_resources", { terminalId: "box::t9" });
  });

  it("shows no peak section without values", async () => {
    const { open } = await setup({
      terminal_processes: [proc(10, "zsh", 5, 0)],
      terminal_resources: resources(),
    });
    await open();
    expect(overlay()).toContain("zsh");
    expect(overlay()).not.toContain("peak");
  });

  it("says so for an exited terminal without processes", async () => {
    const { open } = await setup({ terminal_processes: [], terminal_resources: resources() });
    await open();
    expect(overlay()).toContain("No running processes.");
  });

  it("keeps the list when only the peak request fails", async () => {
    const { open } = await setup({
      terminal_processes: [proc(10, "zsh", 5, 0)],
      terminal_resources: new Error("unknown_method"),
    });
    await open();
    expect(overlay()).toContain("zsh");
    expect(overlay()).not.toContain("peak");
  });

  it("hides the button on an older server", async () => {
    const { el, open, fixture } = await setup({
      terminal_processes: new Error("unknown_method"),
    });
    await open();
    fixture.detectChanges();
    expect(el.querySelector("button")).toBeNull();
  });

  it("shows the error of another failure", async () => {
    const { open } = await setup({ terminal_processes: new Error("machine offline") });
    await open();
    expect(overlay()).toContain("machine offline");
  });
});
