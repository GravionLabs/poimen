// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { settle } from "../core/shown-request.fixtures";
import { TauriBridge } from "../core/tauri";
import { WorktreeRuleAsks, type WorktreeRuleRequest } from "../core/worktree-rule";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { WorktreeRuleDialog } from "./worktree-rule-dialog";

const request: WorktreeRuleRequest = {
  id: "w1",
  callerName: "lead",
  repository: "/w/api",
  text: "claude 'implement #7'",
  limit: 4,
};

function setup(current: WorktreeRuleRequest | null) {
  const rules = {
    current: signal(current),
    error: signal<string | null>(null),
    answer: vi.fn(),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: WorktreeRuleAsks, useValue: rules }] });
  TestBed.overrideComponent(WorktreeRuleDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/worktree-rule-dialog/worktree-rule-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(WorktreeRuleDialog);
  fixture.detectChanges();
  settle();
  return { rules, fixture, root: fixture.nativeElement as HTMLElement };
}

function type(root: HTMLElement, value: string): void {
  const input = root.querySelector<HTMLInputElement>(".limit input")!;
  input.value = value;
  input.dispatchEvent(new Event("input"));
}

describe("WorktreeRuleDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  afterEach(() => vi.restoreAllMocks());

  it("shows nothing without a question", () => {
    expect(setup(null).root.querySelector(".dialog")).toBeNull();
  });

  it("asks the question with the caller, the repository, the prompt and the limit", () => {
    const { root } = setup(request);
    expect(root.querySelector("h2")?.textContent?.trim()).toBe(
      "Allow agents to start agents on new worktrees without asking?",
    );
    expect(root.textContent).toContain("lead");
    expect(root.textContent).toContain("/w/api");
    expect(root.querySelector(".text")?.textContent).toBe("claude 'implement #7'");
    expect(root.querySelector<HTMLInputElement>(".limit input")?.value).toBe("4");
  });

  it("allows with the shown limit, or with the one the user typed", () => {
    const { root, rules, fixture } = setup(request);
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(rules.answer).toHaveBeenLastCalledWith("w1", true, 4);
    type(root, "7");
    type(root, "0");
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(rules.answer).toHaveBeenLastCalledWith("w1", true, 7);
  });

  it("answers no with the button and with Escape, and focuses inside", () => {
    focusOpener();
    const { root, rules } = setup(request);
    expectFocusInside(root);
    root.querySelector<HTMLButtonElement>(".deny")!.click();
    press("Escape");
    expect(rules.answer.mock.calls).toEqual([
      ["w1", false],
      ["w1", false],
    ]);
  });

  const wire = { caller_name: "lead", repository: "/w/api", text: "go", limit: 4 };

  it("answers at most the request that was on screen: double click, click after a timeout", async () => {
    const invoke = vi.fn().mockResolvedValue(undefined);
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [{ provide: TauriBridge, useValue: { invoke, listen: vi.fn() } }],
    });
    TestBed.overrideComponent(WorktreeRuleDialog, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/worktree-rule-dialog/worktree-rule-dialog.html", "utf8"),
      },
    });
    const asks = TestBed.inject(WorktreeRuleAsks);
    const ask = (id: string) =>
      asks.handle({ kind: "agent.worktree_rule_requested", data: { ...wire, id } } as never);
    for (const id of ["a", "b", "c"]) ask(id);
    const fixture = TestBed.createComponent(WorktreeRuleDialog);
    fixture.detectChanges();
    const allow = () =>
      (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>(".allow")!.click();
    const answered = () =>
      invoke.mock.calls
        .filter(([c]) => c === "agent_worktree_rule_answer")
        .map(([, args]) => args.id);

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
    asks.handle({ kind: "agent.worktree_rule_resolved", data: { id: "b" } } as never);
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
