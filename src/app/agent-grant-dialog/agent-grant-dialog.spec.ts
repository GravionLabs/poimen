// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AgentGrants, type GrantRequest } from "../core/agent-grants";
import { settle } from "../core/shown-request.fixtures";
import { TauriBridge } from "../core/tauri";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { AgentGrantDialog } from "./agent-grant-dialog";

function setup(request: GrantRequest | null) {
  const grants = {
    current: signal(request),
    waiting: signal(request ? 1 : 0),
    error: signal<string | null>(null),
    answer: vi.fn(),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: AgentGrants, useValue: grants }] });
  TestBed.overrideComponent(AgentGrantDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/agent-grant-dialog/agent-grant-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(AgentGrantDialog);
  fixture.detectChanges();
  settle();
  return { grants, fixture, root: fixture.nativeElement as HTMLElement };
}

const request: GrantRequest = {
  id: "g1",
  leadName: "lead",
  plan: "ship M016 in api and web",
  spaces: [
    { id: "s1", name: "api", path: "/w/api" },
    { id: "s2", name: "web" },
  ],
  tools: ["start_agent", "prompt_agent"],
  maxAgents: 3,
  worktrees: false,
  durationS: 28800,
};

describe("AgentGrantDialog", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  afterEach(() => vi.restoreAllMocks());

  it("shows nothing without a request", () => {
    expect(setup(null).root.querySelector(".dialog")).toBeNull();
  });

  it("shows the agent, the plan, the spaces with paths, the tools, the limit and the end", () => {
    const { root } = setup(request);
    expect(root.querySelector("h2")?.textContent).toContain("lead");
    expect(root.querySelector(".text")?.textContent).toBe("ship M016 in api and web");
    const spaces = [...root.querySelectorAll(".spaces li")].map((li) => li.textContent?.trim());
    expect(spaces[0]).toContain("/w/api");
    expect(spaces[1]).toBe("web");
    expect(root.textContent).toContain("start_agent, prompt_agent");
    expect(root.querySelector<HTMLInputElement>(".limit input")?.value).toBe("3");
    expect(root.textContent).toContain("8 hours");
  });

  it.each([
    ["a zero-width character", "a\u200bpi", "a\\u{200B}pi"],
    ["a bidirectional override", "\u202eipa\u202c", "\\u{202E}ipa\\u{202C}"],
  ])("shows %s in the plan and the names, with a warning", (_, raw, shown) => {
    const inPlan = setup({ ...request, plan: raw }).root;
    expect(inPlan.querySelector(".text")?.textContent).toBe(shown);
    expect(inPlan.querySelector('[data-testid="hidden-characters"]')).not.toBeNull();
    const lead = setup({ ...request, leadName: raw }).root;
    expect(lead.querySelector("h2 strong")?.textContent).toBe(shown);
    expect(lead.textContent).toContain(`when ${shown} ends`);
    expect(lead.querySelector('[data-testid="hidden-characters"]')).not.toBeNull();
    // Only a space carries it: the warning looks into the list too.
    const space = setup({ ...request, spaces: [{ id: "s1", name: raw, path: `/w/${raw}` }] }).root;
    expect(space.querySelector(".spaces strong")?.textContent).toBe(shown);
    expect(space.querySelector(".spaces .path")?.textContent).toBe(`/w/${shown}`);
    expect(space.querySelector('[data-testid="hidden-characters"]')).not.toBeNull();
  });

  it("warns of nothing for a plain request", () => {
    const { root } = setup(request);
    expect(root.querySelector('[data-testid="hidden-characters"]')).toBeNull();
  });

  it("allows the whole plan as asked", () => {
    const { root, grants } = setup(request);
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(grants.answer).toHaveBeenCalledWith("g1", true, undefined, undefined, undefined);
  });

  it("shows the worktree line only when the lead asked for it", () => {
    expect(setup(request).root.querySelector(".worktrees")).toBeNull();
    const { root } = setup({ ...request, worktrees: true });
    const line = root.querySelector(".worktrees");
    expect(line?.textContent).toContain("May start agents in new worktrees of these repositories");
    expect(line?.querySelector<HTMLInputElement>("input")?.checked).toBe(true);
    expect(root.querySelector(".worktrees-hint")?.textContent).toContain("not how many worktrees");
  });

  it("allows worktrees as asked, and unchecking them sends worktrees: false", () => {
    const { root, grants, fixture } = setup({ ...request, worktrees: true });
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(grants.answer).toHaveBeenLastCalledWith("g1", true, undefined, undefined, undefined);
    root.querySelector<HTMLInputElement>(".worktrees input")!.click();
    fixture.detectChanges();
    expect(root.querySelector<HTMLInputElement>(".worktrees input")!.checked).toBe(false);
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(grants.answer).toHaveBeenLastCalledWith("g1", true, undefined, undefined, false);
  });

  it("narrows: a space left out and a lower limit, never a higher one", () => {
    const { root, grants, fixture } = setup(request);
    root.querySelectorAll<HTMLInputElement>(".spaces input")[1]!.click();
    const limit = root.querySelector<HTMLInputElement>(".limit input")!;
    limit.value = "2";
    limit.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(grants.answer).toHaveBeenLastCalledWith("g1", true, ["s1"], 2, undefined);
    limit.value = "9";
    limit.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>(".allow")!.click();
    expect(grants.answer).toHaveBeenLastCalledWith("g1", true, ["s1"], undefined, undefined);
  });

  it("cannot allow with no space left", () => {
    const { root, grants, fixture } = setup(request);
    for (const box of root.querySelectorAll<HTMLInputElement>(".spaces input")) box.click();
    fixture.detectChanges();
    const allow = root.querySelector<HTMLButtonElement>(".allow")!;
    expect(allow.disabled).toBe(true);
    allow.click();
    expect(grants.answer).not.toHaveBeenCalled();
  });

  it("denies on the Deny button, the backdrop and Escape", () => {
    const { root, grants } = setup(request);
    root.querySelector<HTMLButtonElement>(".deny")!.click();
    expect(grants.answer).toHaveBeenLastCalledWith("g1", false);
    root.querySelector<HTMLElement>("dialog")!.click();
    expect(grants.answer).toHaveBeenCalledTimes(2);
  });

  it("takes the focus on Cancel, Escape denies, Enter does not allow, the focus goes back", async () => {
    const opener = focusOpener();
    const { grants, fixture, root } = setup(request);
    await fixture.whenStable();
    expectFocusInside(root);
    press("Enter", { key: "Enter" });
    expect(grants.answer).not.toHaveBeenCalled();
    press("Escape");
    expect(grants.answer).toHaveBeenLastCalledWith("g1", false);
    grants.current.set(null);
    fixture.detectChanges();
    expect(document.activeElement).toBe(opener);
  });

  const wire = { lead_name: "lead", spaces: [{ id: "s1", name: "api" }], tools: ["prompt_agent"] };

  it("answers at most the request that was on screen: double click, click after a timeout", async () => {
    const invoke = vi.fn().mockResolvedValue(undefined);
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [{ provide: TauriBridge, useValue: { invoke, listen: vi.fn() } }],
    });
    TestBed.overrideComponent(AgentGrantDialog, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/agent-grant-dialog/agent-grant-dialog.html", "utf8"),
      },
    });
    const asks = TestBed.inject(AgentGrants);
    const ask = (id: string) =>
      asks.handle({ kind: "agent.grant_requested", data: { ...wire, id } } as never);
    for (const id of ["a", "b", "c"]) ask(id);
    const fixture = TestBed.createComponent(AgentGrantDialog);
    fixture.detectChanges();
    const allow = () =>
      (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>(".allow")!.click();
    const answered = () =>
      invoke.mock.calls.filter(([c]) => c === "agent_grant_answer").map(([, args]) => args.id);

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
    asks.handle({ kind: "agent.grant_resolved", data: { id: "b" } } as never);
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
