// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AnswerResult, Bridge, Machine, PromptResult } from "../bridge";
import { AgentActions } from "./agent-actions";
import { Fleet } from "./fleet";
import { Agent, Question, Terminal } from "./machine-model";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

const COLOR: Question = {
  id: "q-1",
  kind: "question",
  text: "Which color?",
  choices: ["Red", "Blue"],
  asked_at: 1,
};
const PERMISSION: Question = {
  id: "q-2",
  kind: "permission",
  text: "Bash: ls",
  choices: ["allow once", "deny"],
  asked_at: 2,
};
const NOT_ALLOWED = {
  code: "not_allowed",
  message: "this device may not answer permission requests (allow_approvals is off)",
};

const terminal = (agent: Agent | undefined, id = "t1"): Terminal => ({
  id,
  space_id: "s1",
  name: id,
  status: "running",
  agent,
});

function setup(agent: Agent | undefined) {
  const bridge = {
    agentAnswer: vi.fn((_m: string, _t: string, _q: string, _c: string): Promise<AnswerResult> =>
      Promise.resolve({ answered: true }),
    ),
    agentPrompt: vi.fn((_m: string, _t: string, _text: string): Promise<PromptResult> =>
      Promise.resolve({ sent: true }),
    ),
  };
  TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: bridge }] });
  const fixture = TestBed.createComponent(AgentActions);
  fixture.componentRef.setInput("machineId", "studio");
  fixture.componentRef.setInput("terminal", terminal(agent));
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  const show = (next: Agent | undefined) => {
    fixture.componentRef.setInput("terminal", terminal(next));
    fixture.detectChanges();
  };
  const choices = () => [...el.querySelectorAll(".choice")].map((b) => b.textContent?.trim());
  const feedback = () => el.querySelector(".feedback")?.textContent?.trim();
  const typePrompt = (text: string) => {
    const input = el.querySelector<HTMLInputElement>(".prompt-text")!;
    input.value = text;
    input.dispatchEvent(new Event("input"));
    fixture.detectChanges();
  };
  return { fixture, el, bridge, settle, show, choices, feedback, typePrompt };
}

const click = (el: HTMLElement, selector: string, index = 0) =>
  el.querySelectorAll<HTMLButtonElement>(selector)[index].click();

describe("AgentActions", () => {
  it("shows the choices of a question and sends the tapped one", async () => {
    const t = setup({ status: "blocked", question: COLOR });
    expect(t.el.querySelector(".question-text")?.textContent).toBe("Which color?");
    expect(t.choices()).toEqual(["Red", "Blue"]);
    click(t.el, ".choice", 1);
    await t.settle();
    expect(t.bridge.agentAnswer).toHaveBeenCalledWith("studio", "t1", "q-1", "Blue");
    expect(t.feedback()).toBe("Answered: Blue");
  });

  it("sends only a choice the question offers", async () => {
    const t = setup({ status: "blocked", question: COLOR });
    await t.fixture.componentInstance.answer(COLOR, "/clear");
    expect(t.bridge.agentAnswer).not.toHaveBeenCalled();
  });

  it("shows that a blocked agent without choices waits on the machine, and no prompt", () => {
    const t = setup({ status: "blocked", message: "Plan ready" });
    expect(t.el.querySelector(".waits")?.textContent).toBe("Waits on the machine");
    expect(t.choices()).toEqual([]);
    expect(t.el.querySelector(".prompt")).toBeNull();
  });

  it("shows a stale refusal, hides that question and offers the next one the list brings", async () => {
    const t = setup({ status: "blocked", question: COLOR });
    t.bridge.agentAnswer.mockResolvedValueOnce({ answered: false, refused: "stale" });
    click(t.el, ".choice");
    await t.settle();
    expect(t.feedback()).toBe(
      "This question was answered elsewhere or is no longer open. Refreshing…",
    );
    expect(t.choices()).toEqual([]);
    // The core asks the terminal list again; it brings the open question.
    t.show({ status: "blocked", question: { ...COLOR, id: "q-3", choices: ["Green", "Gray"] } });
    expect(t.choices()).toEqual(["Green", "Gray"]);
  });

  it("offers no permission choices of a machine that refused approvals until it reconnects", async () => {
    const t = setup({ status: "blocked", question: PERMISSION });
    expect(t.choices()).toEqual(["allow once", "deny"]);
    t.bridge.agentAnswer.mockRejectedValueOnce(NOT_ALLOWED);
    click(t.el, ".choice");
    await t.settle();
    expect(t.feedback()).toBe(NOT_ALLOWED.message);
    expect(t.choices()).toEqual([]);
    expect(t.el.querySelector(".waits")?.textContent).toBe("Waits on the machine");

    // Another permission request of the same machine: no choices either; a question still has.
    t.show({ status: "blocked", question: { ...PERMISSION, id: "q-4" } });
    expect(t.choices()).toEqual([]);
    t.show({ status: "blocked", question: COLOR });
    expect(t.choices()).toEqual(["Red", "Blue"]);

    // The connection ended and came back: the machine is asked again.
    const fleet = TestBed.inject(Fleet);
    const studio = (status: Machine["status"]): Machine[] => [
      { machineId: "studio", name: "studio", relayUrl: "", lastSeen: null, status },
    ];
    fleet.connections(studio({ state: "connected", version: "1" }));
    t.show({ status: "blocked", question: { ...PERMISSION, id: "q-5" } });
    expect(t.choices()).toEqual([]);
    fleet.connections(studio({ state: "connecting" }));
    fleet.connections(studio({ state: "connected", version: "1" }));
    t.show({ status: "blocked", question: { ...PERMISSION, id: "q-6" } });
    expect(t.choices()).toEqual(["allow once", "deny"]);
  });

  it("hides the prompt field while the agent works or is blocked", () => {
    const t = setup({ status: "working" });
    expect(t.el.querySelector(".prompt")).toBeNull();
    t.show({ status: "blocked", question: COLOR });
    expect(t.el.querySelector(".prompt")).toBeNull();
    t.show({ status: "done" });
    expect(t.el.querySelector(".prompt")).not.toBeNull();
    t.show(undefined);
    expect(t.el.querySelector(".prompt")).toBeNull();
  });

  it("sends a prompt to an idle agent and clears the field", async () => {
    const t = setup({ status: "done" });
    const send = () => t.el.querySelector<HTMLButtonElement>(".send")!;
    expect(send().disabled).toBe(true);
    t.typePrompt("run the tests again");
    expect(send().disabled).toBe(false);
    send().click();
    await t.settle();
    expect(t.bridge.agentPrompt).toHaveBeenCalledWith("studio", "t1", "run the tests again");
    expect(t.feedback()).toBe("Sent.");
    expect(t.el.querySelector<HTMLInputElement>(".prompt-text")!.value).toBe("");
  });

  it("shows why the agent took no prompt, and the server's refusal of the text verbatim", async () => {
    const t = setup({ status: "done" });
    t.bridge.agentPrompt.mockResolvedValueOnce({ sent: false, refused: "draft" });
    t.typePrompt("go on");
    click(t.el, ".send");
    await t.settle();
    expect(t.feedback()).toBe("The input box on the machine holds unsent text; nothing was sent.");
    expect(t.el.querySelector<HTMLInputElement>(".prompt-text")!.value).toBe("go on");

    t.bridge.agentPrompt.mockRejectedValueOnce({
      code: "invalid_params",
      message: "the prompt must not start with `!` or `/`",
    });
    t.typePrompt("/clear");
    click(t.el, ".send");
    await t.settle();
    expect(t.feedback()).toBe("the prompt must not start with `!` or `/`");
  });
});
