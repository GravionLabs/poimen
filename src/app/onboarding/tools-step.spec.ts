// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SpacesStore, type BackendStatus } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { buttonNamed, useTemplate } from "./testing.mock";
import { ToolsStep } from "./tools-step";

const check = (id: string, status: string, detail?: string, fix?: string) => ({
  id,
  status,
  detail,
  fix,
});

async function setup(answer: () => Promise<unknown>) {
  const bridge = { invoke: vi.fn(answer) };
  const backend = signal<BackendStatus | null>(null);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpacesStore, useValue: { backend } },
    ],
  });
  useTemplate(ToolsStep, "tools-step");
  const fixture = TestBed.createComponent(ToolsStep);
  const settle = async () => {
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(fixture.nativeElement.querySelector("button")!.textContent).toContain("Check again");
    });
  };
  await settle();
  const root = fixture.nativeElement as HTMLElement;
  const row = (id: string) =>
    root.querySelector(`[data-tool="${id}"]`)!.textContent!.replace(/\s+/g, " ").trim();
  return { bridge, backend, root, row, settle };
}

describe("ToolsStep (#1443)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("shows every tool and the login command of a gap, and calls only the local check", async () => {
    const { bridge, root, row } = await setup(async () => ({
      version: "1",
      protocol: 1,
      checks: [
        check("server", "ok"),
        check("git", "ok"),
        check("gh", "ok"),
        check("gh_auth", "missing", "You are not logged into any GitHub hosts.", "gh auth login"),
        check("claude", "ok"),
        check("copilot", "warning", "copilot is not on PATH", "npm install -g @github/copilot"),
        check("hooks_claude", "warning"),
      ],
    }));
    expect(root.querySelectorAll("[data-tool]")).toHaveLength(5);
    expect(row("git")).toContain("✓ ok");
    expect(row("gh_auth")).toContain("gh auth login");
    expect(row("gh_auth")).toContain("not logged into");
    expect(row("copilot")).toContain("npm install -g @github/copilot");
    expect(bridge.invoke.mock.calls).toEqual([["local_check"]]);
  });

  it("says the login was not checked without gh", async () => {
    const { row } = await setup(async () => ({
      checks: [check("gh", "missing", "gh is not on PATH", "install the GitHub CLI")],
    }));
    expect(row("gh")).toContain("✕ missing");
    expect(row("gh_auth")).toContain("not checked");
  });

  it("says not signed in for a login that is missing, not missing", async () => {
    const { row } = await setup(async () => ({
      checks: [
        check("gh", "ok"),
        check("gh_auth", "missing", "You are not logged into any GitHub hosts.", "gh auth login"),
      ],
    }));
    expect(row("gh_auth")).toContain("! not signed in");
    expect(row("gh_auth")).not.toContain("missing");
  });

  it("says optional for a warning, and missing only for a tool not on PATH", async () => {
    const { row } = await setup(async () => ({
      checks: [
        check(
          "claude",
          "missing",
          "claude is not on PATH",
          "npm install -g @anthropic-ai/claude-code",
        ),
        check("copilot", "warning", "copilot is not on PATH", "npm install -g @github/copilot"),
      ],
    }));
    expect(row("copilot")).toContain("! optional");
    expect(row("copilot")).not.toContain("missing");
    expect(row("claude")).toContain("✕ missing");
  });

  it("shows why the check did not run and checks again on request", async () => {
    let fail = true;
    const { root, settle, row } = await setup(async () => {
      if (fail) throw new Error("the server is not running");
      return { checks: [check("git", "ok")] };
    });
    expect(root.querySelector(".error")!.textContent).toContain("the server is not running");
    fail = false;
    buttonNamed(root, "Check again").click();
    await settle();
    expect(root.querySelector(".error")).toBeNull();
    expect(row("git")).toContain("✓ ok");
  });

  it("reports an unreadable answer", async () => {
    const { root } = await setup(async () => ({ nope: true }));
    expect(root.querySelector(".error")!.textContent).toContain("unreadable");
  });

  it("checks again when the server becomes ready", async () => {
    const { bridge, backend, settle } = await setup(async () => ({ checks: [] }));
    expect(bridge.invoke).toHaveBeenCalledTimes(1);
    backend.set({ state: "started", reason: null });
    await settle();
    expect(bridge.invoke).toHaveBeenCalledTimes(2);
  });
});
