// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AnswerResult, Bridge, Machine, MachineData, PromptResult } from "../bridge";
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

type Pending = {
  resolve: (result: PromptResult) => void;
  reject: (error: unknown) => void;
};

const terminal = (agent: Agent | undefined, id = "t1"): Terminal => ({
  id,
  space_id: "s1",
  name: id,
  status: "running",
  agent,
});

function setup(agent: Agent | undefined) {
  /** Delivers a `terminal.list` of the machine, once the fleet listens. */
  let listed: (ids: string[]) => void = () => undefined;
  const bridge = {
    agentAnswer: vi.fn((_m: string, _t: string, _q: string, _c: string): Promise<AnswerResult> =>
      Promise.resolve({ answered: true }),
    ),
    agentPrompt: vi.fn((_m: string, _t: string, _text: string): Promise<PromptResult> =>
      Promise.resolve({ sent: true }),
    ),
    machineData: vi.fn((): Promise<MachineData[]> => Promise.resolve([])),
    onMachineData: vi.fn((received: (data: MachineData) => void) => {
      listed = (ids) =>
        received({
          machineId: "studio",
          kind: "answer",
          method: "terminal.list",
          result: { terminals: ids.map((id) => terminal({ status: "done" }, id)) },
        });
      return Promise.resolve(() => undefined);
    }),
  };
  TestBed.configureTestingModule({ providers: [{ provide: Bridge, useValue: bridge }] });
  const render = (next: Agent | undefined) => {
    const created = TestBed.createComponent(AgentActions);
    created.componentRef.setInput("machineId", "studio");
    created.componentRef.setInput("terminal", terminal(next));
    created.detectChanges();
    return created;
  };
  let fixture = render(agent);
  let el = fixture.nativeElement as HTMLElement;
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
  /** The connection drops: the view is destroyed. */
  const drop = () => fixture.destroy();
  /** The machine is connected again: a new view of the same terminal. */
  const reconnect = (next: Agent | undefined) => {
    fixture = render(next);
    el = fixture.nativeElement as HTMLElement;
  };
  const field = () => el.querySelector<HTMLInputElement>(".prompt-text")?.value;
  return {
    get fixture() {
      return fixture;
    },
    get el() {
      return el;
    },
    bridge,
    settle,
    show,
    choices,
    feedback,
    typePrompt,
    drop,
    reconnect,
    field,
    list: (ids: string[]) => listed(ids),
  };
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
    const fleet = TestBed.inject(Fleet);
    const studio = (connection: number): Machine[] => [
      {
        machineId: "studio",
        name: "studio",
        relayUrl: "",
        lastSeen: null,
        status: { state: "connected", version: "1" },
        retryAt: null,
        connection,
      },
    ];
    fleet.connections(studio(1));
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

    // A fresh list of the same connection keeps the refusal; the next connection is asked again.
    fleet.connections(studio(1));
    t.show({ status: "blocked", question: { ...PERMISSION, id: "q-5" } });
    expect(t.choices()).toEqual([]);
    fleet.connections(studio(2));
    t.show({ status: "blocked", question: { ...PERMISSION, id: "q-6" } });
    expect(t.choices()).toEqual(["allow once", "deny"]);
  });

  it("hides an answered question until the list brings the next one", async () => {
    const t = setup({ status: "blocked", question: COLOR });
    click(t.el, ".choice");
    await t.settle();
    expect(t.feedback()).toBe("Answered: Red");
    // The status event after the answer keeps the old question until the terminal list arrives.
    t.show({ status: "blocked", question: COLOR });
    expect(t.choices()).toEqual([]);
    t.show({ status: "blocked", question: { ...COLOR, id: "q-3" } });
    expect(t.choices()).toEqual(["Red", "Blue"]);
  });

  it("drops the feedback once the agent's state moved on", async () => {
    const t = setup({ status: "blocked", question: COLOR });
    t.bridge.agentAnswer.mockResolvedValueOnce({ answered: false, refused: "stale" });
    click(t.el, ".choice");
    await t.settle();
    expect(t.feedback()).toContain("Refreshing…");
    t.show({ status: "blocked", question: { ...COLOR, id: "q-3" } });
    expect(t.feedback()).toBeUndefined();

    t.bridge.agentAnswer.mockRejectedValueOnce({ code: "timeout", message: "no answer in time" });
    click(t.el, ".choice");
    await t.settle();
    expect(t.feedback()).toBe("no answer in time");
    t.show({ status: "done" });
    expect(t.feedback()).toBeUndefined();
  });

  it("keeps a success when the action moved the agent on, until the next action", async () => {
    const t = setup({ status: "blocked", question: COLOR });
    click(t.el, ".choice");
    await t.settle();
    expect(t.feedback()).toBe("Answered: Red");
    t.show({ status: "working" });
    expect(t.feedback()).toBe("Answered: Red");

    // The status event of the prompt arrives before the call's reply.
    t.show({ status: "done" });
    let resolve: (result: PromptResult) => void = () => undefined;
    t.bridge.agentPrompt.mockReturnValueOnce(new Promise((r) => (resolve = r)));
    t.typePrompt("go on");
    click(t.el, ".send");
    t.fixture.detectChanges();
    expect(t.feedback()).toBeUndefined();
    t.show({ status: "working" });
    resolve({ sent: true });
    await t.settle();
    expect(t.feedback()).toBe("Sent.");
  });

  it("sends one answer for a double tap", async () => {
    const t = setup({ status: "blocked", question: COLOR });
    let resolve: (result: AnswerResult) => void = () => undefined;
    t.bridge.agentAnswer.mockReturnValueOnce(new Promise((r) => (resolve = r)));
    const actions = t.fixture.componentInstance;
    const first = actions.answer(COLOR, "Red");
    await actions.answer(COLOR, "Blue");
    resolve({ answered: true });
    await first;
    expect(t.bridge.agentAnswer).toHaveBeenCalledTimes(1);
    expect(t.bridge.agentAnswer).toHaveBeenCalledWith("studio", "t1", "q-1", "Red");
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

  it("keeps the draft of a terminal over a reconnect, until the terminal is gone", async () => {
    const t = setup({ status: "done" });
    await TestBed.inject(Fleet).start();
    t.typePrompt("run the tests again");
    t.drop();
    t.list(["t1", "t2"]);
    t.reconnect({ status: "done" });
    expect(t.field()).toBe("run the tests again");

    t.drop();
    t.list(["t2"]);
    t.reconnect({ status: "done" });
    expect(t.field()).toBe("");
  });

  it.each([
    {
      name: "sent",
      reply: (p: Pending) => p.resolve({ sent: true }),
      shown: "Sent.",
      draft: "",
    },
    {
      name: "refused",
      reply: (p: Pending) => p.resolve({ sent: false, refused: "working" }),
      shown: "The agent is working on a turn; nothing was sent.",
      draft: "go on",
    },
    {
      name: "not known, connection ended",
      reply: (p: Pending) =>
        p.reject({ code: "connection_ended", message: "the connection ended" }),
      shown: "Not known whether the prompt was sent: the connection dropped.",
      draft: "go on",
    },
    {
      name: "not known, no answer in time",
      reply: (p: Pending) => p.reject({ code: "timeout", message: "no answer in time" }),
      shown: "Not known whether the prompt was sent: the machine did not answer in time.",
      draft: "go on",
    },
  ])(
    "shows after a reconnect what became of a prompt sent before it: $name",
    async ({ reply, shown, draft }) => {
      const t = setup({ status: "done" });
      const pending = {} as Pending;
      t.bridge.agentPrompt.mockReturnValueOnce(
        new Promise((resolve, reject) => Object.assign(pending, { resolve, reject })),
      );
      t.typePrompt("go on");
      click(t.el, ".send");
      t.drop();
      // Still in flight when the view is back: the same prompt cannot be sent a second time.
      t.reconnect({ status: "done" });
      expect(t.el.querySelector<HTMLButtonElement>(".send")!.disabled).toBe(true);
      await t.fixture.componentInstance.send();
      reply(pending);
      await t.settle();
      expect(t.feedback()).toBe(shown);
      expect(t.field()).toBe(draft);
      expect(t.bridge.agentPrompt).toHaveBeenCalledTimes(1);
    },
  );

  it("shows a prompt's result of before the drop though the agent moved on, until the next action", async () => {
    const t = setup({ status: "done" });
    t.bridge.agentPrompt.mockResolvedValueOnce({ sent: false, refused: "draft" });
    t.typePrompt("go on");
    click(t.el, ".send");
    await t.settle();
    t.drop();
    t.reconnect({ status: "idle" });
    expect(t.feedback()).toBe("The input box on the machine holds unsent text; nothing was sent.");

    click(t.el, ".send");
    await t.settle();
    expect(t.feedback()).toBe("Sent.");
  });

  it("keeps an unknown result while the agent's state changes, and does not send again", async () => {
    const t = setup({ status: "done" });
    t.bridge.agentPrompt.mockRejectedValueOnce({ code: "connection_ended", message: "ended" });
    t.typePrompt("go on");
    click(t.el, ".send");
    await t.settle();
    t.show({ status: "working" });
    expect(t.feedback()).toBe("Not known whether the prompt was sent: the connection dropped.");
    expect(t.bridge.agentPrompt).toHaveBeenCalledTimes(1);
  });

  it("keeps what was typed while a prompt was in flight", async () => {
    const t = setup({ status: "done" });
    let resolve: (result: PromptResult) => void = () => undefined;
    t.bridge.agentPrompt.mockReturnValueOnce(new Promise((r) => (resolve = r)));
    t.typePrompt("go on");
    click(t.el, ".send");
    t.typePrompt("then commit");
    resolve({ sent: true });
    await t.settle();
    expect(t.field()).toBe("then commit");
  });
});
