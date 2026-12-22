// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { getTestBed, TestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxField, HxInput } from "@gravionlabs/helix-ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AgentPrompts, type PromptOutcome } from "../core/agent-prompt";
import type { Terminal } from "../core/snapshot";
import { PromptBar } from "./prompt-bar";

const pane: Terminal = {
  terminal_id: "w1:p2",
  tab_id: "w1:t1",
  space_id: "w1",
  agent: "claude",
  agent_status: "idle",
  cwd: "/work/app",
};

async function mount(outcome: PromptOutcome) {
  const send = vi.fn(async () => outcome);
  const draft = vi.fn(async () => undefined);
  TestBed.configureTestingModule({
    providers: [{ provide: AgentPrompts, useValue: { send, draft } }],
  });
  TestBed.overrideComponent(PromptBar, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      imports: [HxField, HxInput],
      template: readFileSync("src/app/prompt-bar/prompt-bar.html", "utf8"),
    },
  });
  const create = () => {
    const fixture = TestBed.createComponent(PromptBar);
    // JIT without the Angular compiler transform cannot resolve signal inputs.
    Object.assign(fixture.componentInstance, { pane: signal(pane) });
    fixture.detectChanges();
    const el: HTMLElement = fixture.nativeElement;
    return { fixture, el, input: el.querySelector("input")! };
  };
  const { fixture, el, input } = create();
  const submit = async (text: string) => {
    input.value = text;
    input.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    el.querySelector("form")!.dispatchEvent(new Event("submit"));
    await fixture.whenStable();
    fixture.detectChanges();
  };
  const type = async (text: string) => {
    input.value = text;
    input.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    await fixture.whenStable();
  };
  return { send, draft, el, input, submit, type, fixture, create };
}

describe("PromptBar", () => {
  afterEach(() => TestBed.resetTestingModule());
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      errorOnUnknownElements: true,
    });
  });

  it("sends the trimmed text to the pane and clears the input", async () => {
    const { send, el, input, submit } = await mount({ kind: "started", status: "working" });
    await submit("  fix the test ");
    expect(send).toHaveBeenCalledWith("w1:p2", "fix the test");
    expect(input.value).toBe("");
    expect(el.querySelector(".result")!.textContent).toContain("working");
  });

  it("shows a stalled result", async () => {
    const { el, submit } = await mount({ kind: "stalled" });
    await submit("go");
    expect(el.querySelector(".result")!.textContent).toContain("stalled");
  });

  it("shows a timeout and keeps the text for a retry", async () => {
    const { el, input, submit } = await mount({ kind: "timeout" });
    await submit("go");
    expect(el.querySelector(".result")!.textContent).toContain("Timed out");
    expect(el.querySelector(".result")!.classList).toContain("failed");
    expect(input.value).toBe("go");
  });

  it("sends nothing for blank text", async () => {
    const { send, submit } = await mount({ kind: "stalled" });
    await submit("   ");
    expect(send).not.toHaveBeenCalled();
  });

  it("tells the backend while the bar holds text and clears it when the text is gone", async () => {
    const { draft, type } = await mount({ kind: "stalled" });
    expect(draft).not.toHaveBeenCalled();
    await type("fix");
    await type("fix the");
    expect(draft.mock.calls).toEqual([["w1:p2", true]]);
    await type("  ");
    expect(draft.mock.calls).toEqual([
      ["w1:p2", true],
      ["w1:p2", false],
    ]);
  });

  it("clears the draft when the prompt is sent", async () => {
    const { draft, submit } = await mount({ kind: "started", status: "working" });
    await submit("go");
    expect(draft.mock.calls).toEqual([
      ["w1:p2", true],
      ["w1:p2", false],
    ]);
  });

  it("keeps the draft after a failed send", async () => {
    const { draft, submit } = await mount({ kind: "timeout" });
    await submit("go");
    expect(draft.mock.calls).toEqual([["w1:p2", true]]);
  });

  it("restores the text and keeps the draft when the bar is destroyed and created again", async () => {
    const { draft, type, fixture, create } = await mount({ kind: "stalled" });
    await type("later");
    fixture.destroy();
    expect(create().input.value).toBe("later");
    expect(draft.mock.calls).toEqual([["w1:p2", true]]);
  });

  it("keeps a bar made during a send from sending again, and empties it after", async () => {
    const { send, type, el, fixture, create } = await mount({ kind: "stalled" });
    let answer!: (outcome: PromptOutcome) => void;
    send.mockImplementation(() => new Promise<PromptOutcome>((resolve) => (answer = resolve)));
    await type("go");
    el.querySelector("form")!.dispatchEvent(new Event("submit"));
    fixture.destroy();
    const next = create();
    expect(next.input.disabled).toBe(true);
    answer({ kind: "started", status: "working" });
    await next.fixture.whenStable();
    next.fixture.detectChanges();
    expect(next.input.value).toBe("");
    expect(next.input.disabled).toBe(false);
  });
});
