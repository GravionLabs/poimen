// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AgentConfirm, type ConfirmRequest } from "../core/agent-confirm";
import { AgentGrantDialog } from "../agent-grant-dialog/agent-grant-dialog";
import { settle } from "../core/shown-request.fixtures";
import { TauriBridge } from "../core/tauri";
import { AgentConfirmDialog } from "./agent-confirm-dialog";
import { WorktreeRuleDialog } from "../worktree-rule-dialog/worktree-rule-dialog";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";

function setup(request: ConfirmRequest | null) {
  const confirm = {
    current: signal(request),
    waiting: signal(request ? 1 : 0),
    error: signal<string | null>(null),
    answer: vi.fn(),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: AgentConfirm, useValue: confirm }] });
  TestBed.overrideComponent(AgentConfirmDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/agent-confirm-dialog/agent-confirm-dialog.html", "utf8"),
    },
  });
  // The worktree rule and grant dialogs have specs of their own; here they only have to exist.
  TestBed.overrideComponent(WorktreeRuleDialog, {
    set: { templateUrl: undefined, styleUrl: undefined, template: "" },
  });
  TestBed.overrideComponent(AgentGrantDialog, {
    set: { templateUrl: undefined, styleUrl: undefined, template: "" },
  });
  const fixture = TestBed.createComponent(AgentConfirmDialog);
  fixture.detectChanges();
  settle();
  return { confirm, fixture, root: fixture.nativeElement as HTMLElement };
}

const request: ConfirmRequest = {
  id: "c1",
  callerName: "lead",
  action: "prompt_agent",
  spaceName: "api",
  text: "run the tests",
};

describe("AgentConfirmDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  afterEach(() => vi.restoreAllMocks());

  it("shows nothing without a question", () => {
    expect(setup(null).root.querySelector(".dialog")).toBeNull();
  });

  it("names who asks, what and where, and answers per button", () => {
    const { root, confirm } = setup(request);
    expect(root.querySelector("h2")?.textContent).toMatch(
      /lead\s+wants to prompt an agent\s+in\s+api/,
    );
    expect(root.querySelector(".text")?.textContent).toBe("run the tests");
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(confirm.answer).toHaveBeenLastCalledWith("c1", true);
    root.querySelector<HTMLButtonElement>(".decline")!.click();
    expect(confirm.answer).toHaveBeenLastCalledWith("c1", false);
  });

  it("declines on the backdrop and on Escape", () => {
    const { root, confirm } = setup({ ...request, action: "start_agent", text: "claude" });
    expect(root.querySelector("h2")?.textContent).toContain("start an agent");
    root.querySelector<HTMLElement>("dialog")!.click();
    expect(confirm.answer).toHaveBeenLastCalledWith("c1", false);
    root
      .querySelector<HTMLElement>("dialog")!
      .dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(confirm.answer).toHaveBeenCalledTimes(2);
  });

  it("takes the focus on Decline, Escape declines, Enter does not allow, the focus goes back", async () => {
    const opener = focusOpener();
    const { confirm, fixture, root } = setup(request);
    await fixture.whenStable();
    expectFocusInside(root);
    expect(document.activeElement?.textContent).toContain("Decline");
    press("Enter", { key: "Enter" });
    expect(confirm.answer).not.toHaveBeenCalledWith("c1", true);
    press("Escape");
    expect(confirm.answer).toHaveBeenLastCalledWith("c1", false);
    confirm.current.set(null);
    fixture.detectChanges();
    expect(document.activeElement).toBe(opener);
  });

  const wire = { caller_name: "lead", action: "prompt_agent", space_name: "api", text: "go" };

  it("answers at most the request that was on screen: double click, click after a timeout", async () => {
    const invoke = vi.fn().mockResolvedValue(undefined);
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [{ provide: TauriBridge, useValue: { invoke, listen: vi.fn() } }],
    });
    TestBed.overrideComponent(AgentConfirmDialog, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/agent-confirm-dialog/agent-confirm-dialog.html", "utf8"),
      },
    });
    TestBed.overrideComponent(WorktreeRuleDialog, {
      set: { templateUrl: undefined, styleUrl: undefined, template: "" },
    });
    TestBed.overrideComponent(AgentGrantDialog, {
      set: { templateUrl: undefined, styleUrl: undefined, template: "" },
    });
    const asks = TestBed.inject(AgentConfirm);
    const ask = (id: string) =>
      asks.handle({ kind: "agent.confirm_requested", data: { ...wire, id } } as never);
    for (const id of ["a", "b", "c"]) ask(id);
    const fixture = TestBed.createComponent(AgentConfirmDialog);
    fixture.detectChanges();
    const allow = () =>
      (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>(".allow")!.click();
    const answered = () =>
      invoke.mock.calls.filter(([c]) => c === "agent_confirm_answer").map(([, args]) => args.id);

    settle();
    allow();
    await Promise.resolve();
    allow();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(asks.current()?.id).toBe("b");
    allow();
    expect(new Set(answered())).toEqual(new Set(["a"]));

    // "b" times out: the click hits the old screen, then the new one too early.
    settle();
    asks.handle({ kind: "agent.confirm_resolved", data: { id: "b" } } as never);
    allow();
    fixture.detectChanges();
    allow();
    expect(answered()).not.toContain("b");
    expect(answered()).not.toContain("c");

    settle();
    allow();
    expect(answered().at(-1)).toBe("c");
  });
});
