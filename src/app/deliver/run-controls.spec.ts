// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Machines } from "../core/machines";
import { tauri } from "../core/tauri.mock";
import { choose } from "../../testing/select";
import { parseStatus, type Attention, type DeliverStatus, type GroupRun } from "./deliver-status";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { RunControls } from "./run-controls";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const attention = {
  id: "a1",
  reason: "needs-decision",
  needsYou: true,
  choices: ["a", "b"],
};
const raw = (extra: Record<string, unknown> = {}) => ({
  v: 1,
  run: "r1",
  status: "running",
  tasks: [],
  finished: { succeeded: [], failed: [], cancelled: [], skipped: [] },
  attentions: [attention],
  needsYou: true,
  links: [],
  gaps: [],
  lastSeq: 1,
  updated: "2026-11-26T10:00:00.000Z",
  tone: "warning",
  host: {},
  events: [],
  accepts: ["run.stop", "attention.answer"],
  ...extra,
});
const groupRun = (extra: Record<string, unknown> = {}, machine?: string): GroupRun => {
  const status = parseStatus(raw(extra)) as DeliverStatus;
  return {
    key: "k",
    status,
    card: {
      root: "/src/api",
      run: "r1",
      state: { kind: "ok", status },
      ...(machine ? { machine } : {}),
    },
  };
};

async function render(run: GroupRun, withAttention?: Attention) {
  TestBed.resetTestingModule();
  const fixture = TestBed.createComponent(RunControls);
  fixture.componentRef.setInput("run", run);
  if (withAttention) fixture.componentRef.setInput("attention", withAttention);
  const el = fixture.nativeElement as HTMLElement;
  const show = async () => {
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await show();
  return { fixture, el, show };
}

const q = (el: HTMLElement, id: string) => el.querySelector<HTMLElement>(`[data-testid=${id}]`);
const outcomeText = (el: HTMLElement) => q(el, "outcome")?.textContent?.replace(/\s+/g, " ").trim();
/** The run as it is after the writer reported `commands`. */
const withCommands = (commands: unknown[]) => groupRun({ commands }).status;

beforeEach(() => {
  tauri.reset();
  tauri.answer("deliver_run_command", () => "c1");
});

describe("stop controls", () => {
  it("show nothing for a run without accepts and a run that only answers", async () => {
    expect(q((await render(groupRun({ accepts: [] }))).el, "stop-controls")).toBeNull();
    expect(
      q((await render(groupRun({ accepts: ["attention.answer"] }))).el, "stop-controls"),
    ).toBeNull();
  });

  it("send Stop after this task at once and then wait for the run", async () => {
    const { el, show } = await render(groupRun());
    q(el, "stop-after")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({
        request: { type: "run.stop", when: "after-task" },
      }),
    );
    expect(outcomeText(el)).toBe("Stop after this task: sent, waiting for the run");
  });

  it("ask before Stop now and send nothing on Cancel", async () => {
    const { el, show } = await render(groupRun());
    q(el, "stop-now")!.click();
    await show();
    expect(tauri.invoke).not.toHaveBeenCalled();
    q(el, "stop-cancel")!.click();
    await show();
    expect(tauri.invoke).not.toHaveBeenCalled();
    expect(q(el, "stop-confirm")).toBeNull();
  });

  it("send Stop now after the confirmation", async () => {
    const { el, show } = await render(groupRun());
    q(el, "stop-now")!.click();
    await show();
    q(el, "stop-confirm")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({ request: { type: "run.stop", when: "now" } }),
    );
  });

  it.each([
    [[{ command: "c1", status: "accepted" }], "Stop after this task: accepted by the run"],
    [[{ command: "c1", status: "applied" }], "Stop after this task: applied"],
    [
      [
        {
          command: "c1",
          status: "rejected",
          reason: "run-finished",
          text: "run already ended",
        },
      ],
      "Stop after this task: rejected (run already ended)",
    ],
  ])("show what the run's events say: %j", async (commands, expected) => {
    const { fixture, el, show } = await render(groupRun());
    q(el, "stop-after")!.click();
    await show();
    expect(outcomeText(el)).toContain("waiting for the run");
    fixture.componentRef.setInput("run", {
      ...groupRun(),
      status: withCommands(commands),
    });
    await show();
    expect(outcomeText(el)).toBe(expected);
  });

  it("show a failed write as not sent", async () => {
    tauri.answer("deliver_run_command", () => {
      throw "no event file";
    });
    const { el, show } = await render(groupRun());
    q(el, "stop-after")!.click();
    await show();
    expect(outcomeText(el)).toBe("Stop after this task: not sent (no event file)");
  });
});

describe("answer field", () => {
  const open = () => parseStatus(raw()) as DeliverStatus;
  const a = () => open().attentions[0]!;

  it("shows for an open attention that needs you, with its choices", async () => {
    const { el } = await render(groupRun(), a());
    expect(q(el, "answer")).not.toBeNull();
    expect(
      [...el.querySelectorAll("[data-testid=choice]")].map((c) => c.textContent?.trim()),
    ).toEqual(["a", "b"]);
    const group = el.querySelector("[role=radiogroup]")!;
    const label = document.getElementById(group.getAttribute("aria-labelledby")!);
    expect(label?.textContent?.trim()).toBe("Choices");
    expect(group.querySelectorAll("input[type=radio]").length).toBe(2);
  });

  it("offers six or more choices as a select and sends the picked one", async () => {
    const choices = ["a", "b", "c", "d", "e", "f"];
    const { el, show } = await render(groupRun(), { ...a(), choices });
    expect(el.querySelector("input[type=radio]")).toBeNull();
    await choose(el.querySelector("hx-select")!, "c", show);
    expect((q(el, "answer-text") as HTMLInputElement).value).toBe("c");
    q(el, "answer-send")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({
        request: {
          type: "attention.answer",
          attention: "a1",
          text: "c",
          choice: "c",
        },
      }),
    );
  });

  it("is not there without accepts, or for an attention that does not need you", async () => {
    expect(q((await render(groupRun({ accepts: ["run.stop"] }), a())).el, "answer")).toBeNull();
    const quiet = { ...a(), needsYou: false };
    expect(q((await render(groupRun(), quiet)).el, "answer")).toBeNull();
  });

  it("sends the text and the picked choice, then waits for the run", async () => {
    const { el, show } = await render(groupRun(), a());
    el.querySelectorAll<HTMLElement>("[data-testid=choice] input")[1]!.click();
    await show();
    const input = q(el, "answer-text") as HTMLInputElement;
    expect(input.value).toBe("b");
    q(el, "answer-send")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({
        request: {
          type: "attention.answer",
          attention: "a1",
          text: "b",
          choice: "b",
        },
      }),
    );
    expect(outcomeText(el)).toMatch(/^Answer to .*: sent, waiting for the run$/);
  });

  const typeAnswer = (el: HTMLElement, text: string) => {
    const input = q(el, "answer-text") as HTMLInputElement;
    input.value = text;
    input.dispatchEvent(new Event("input"));
  };
  const MISSING = "Write an answer or pick a choice.";

  it("says nothing is missing before the first send, nor after one that went through", async () => {
    const { el, show } = await render(groupRun(), a());
    expect(el.textContent).not.toContain(MISSING);
    typeAnswer(el, "yes");
    q(el, "answer-send")!.click();
    await show();
    expect((q(el, "answer-text") as HTMLInputElement).value).toBe("");
    expect(el.textContent).not.toContain(MISSING);
  });

  it("shows a failed send above the Answer button, once, and keeps the text", async () => {
    tauri.answer("deliver_run_command", () => {
      throw "no event file";
    });
    const { el, show } = await render(groupRun(), a());
    typeAnswer(el, "yes");
    q(el, "answer-send")!.click();
    await show();
    expect(el.querySelectorAll("[data-testid=outcome]").length).toBe(1);
    const message = q(el, "outcome")!;
    expect(q(el, "answer")!.contains(message)).toBe(true);
    expect(
      message.compareDocumentPosition(q(el, "answer-send")!) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect((q(el, "answer-text") as HTMLInputElement).value).toBe("yes");
  });

  it.each(["", "   "])("sends nothing for the empty answer %j and says so", async (text) => {
    const { el, show } = await render(groupRun(), a());
    typeAnswer(el, text);
    q(el, "answer-send")!.click();
    await show();
    expect(tauri.invoke).not.toHaveBeenCalled();
    expect(el.textContent).toContain(MISSING);
  });
});

describe("the Stop now dialog", () => {
  it("opens with the focus on Cancel, Escape closes it, returns the focus and sends nothing", async () => {
    const { el, show } = await render(groupRun());
    const opener = focusOpener();
    q(el, "stop-now")!.click();
    await show();
    expectFocusInside(el);
    expect(dialogOf(el).getAttribute("aria-label")).toBe("Stop now?");
    expect(document.activeElement).toBe(q(el, "stop-cancel"));
    press("Escape");
    await show();
    expect(el.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    opener.remove();
    expect(tauri.invoke).not.toHaveBeenCalled();
  });

  it("Enter on the focused Cancel does not stop the run", async () => {
    const { el, show } = await render(groupRun());
    q(el, "stop-now")!.click();
    await show();
    press("Enter");
    await show();
    expect(tauri.invoke).not.toHaveBeenCalled();
  });
});

describe("outcomes after the control is gone", () => {
  const finished = (commands: unknown[]) =>
    ({
      ...groupRun(),
      status: groupRun({ status: "finished", outcome: "cancelled", commands }).status,
    }) as GroupRun;

  it("keeps the outcome of an applied stop on a finished run", async () => {
    const { fixture, el, show } = await render(groupRun());
    q(el, "stop-after")!.click();
    await show();
    fixture.componentRef.setInput("run", finished([{ command: "c1", status: "applied" }]));
    await show();
    expect(q(el, "stop-controls")).toBeNull();
    expect(outcomeText(el)).toBe("Stop after this task: applied");
  });

  it("keeps the rejection `run finished` and shows it as an error", async () => {
    const { fixture, el, show } = await render(groupRun());
    q(el, "stop-after")!.click();
    await show();
    fixture.componentRef.setInput(
      "run",
      finished([
        {
          command: "c1",
          status: "rejected",
          reason: "run-finished",
          text: "it ended",
        },
      ]),
    );
    await show();
    expect(q(el, "outcome")!.tagName).toBe("HX-MESSAGE");
    expect(outcomeText(el)).toBe("Stop after this task: rejected (it ended)");
  });

  it("keeps the outcome of an answer once its attention is resolved", async () => {
    const att = (parseStatus(raw()) as DeliverStatus).attentions[0]!;
    const first = await render(groupRun(), att);
    first.el.querySelector<HTMLInputElement>("[data-testid=answer-text]")!.value = "yes";
    q(first.el, "answer-text")!.dispatchEvent(new Event("input"));
    await first.show();
    q(first.el, "answer-send")!.click();
    await first.show();
    const resolved = {
      ...groupRun(),
      status: groupRun({
        attentions: [],
        commands: [{ command: "c1", status: "applied" }],
      }).status,
    } as GroupRun;
    first.fixture.componentRef.setInput("attention", null);
    first.fixture.componentRef.setInput("run", resolved);
    await first.show();
    const el = first.el;
    expect(outcomeText(el)).toMatch(/^Answer to .*: applied$/);
  });
});

describe("one command at a time and the choice", () => {
  it("disables the stop buttons while the command is pending", async () => {
    const { el, show } = await render(groupRun());
    q(el, "stop-after")!.click();
    await show();
    expect((q(el, "stop-after") as HTMLButtonElement).disabled).toBe(true);
    expect((q(el, "stop-now") as HTMLButtonElement).disabled).toBe(true);
  });

  it("drops the picked choice when the text is edited", async () => {
    const att = (parseStatus(raw()) as DeliverStatus).attentions[0]!;
    const { el, show } = await render(groupRun(), att);
    el.querySelector<HTMLElement>("[data-testid=choice] input")!.click();
    await show();
    const input = q(el, "answer-text") as HTMLInputElement;
    expect(input.value).toBe("a");
    input.value = "no, reject";
    input.dispatchEvent(new Event("input"));
    await show();
    expect(el.querySelector("[data-testid=choice] input:checked")).toBeNull();
    q(el, "answer-send")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith("deliver_run_command", {
      root: "/src/api",
      run: "r1",
      request: {
        type: "attention.answer",
        attention: "a1",
        text: "no, reject",
      },
      ts: expect.any(String),
    });
  });
});

describe("a run on a machine (#1600)", () => {
  const box = {
    name: "box",
    ssh: "box",
    state: "connected",
    serverVersion: "1.0.0",
  };
  const button = (el: HTMLElement, id: string) => q(el, id) as HTMLButtonElement;

  async function renderRemote(machine: object, withAttention?: Attention) {
    tauri.answer("list_machines", () => [machine]);
    const view = await render(groupRun({}, "box"), withAttention);
    await TestBed.inject(Machines).refresh();
    view.fixture.componentRef.changeDetectorRef.markForCheck();
    await view.show();
    return view;
  }

  it("has the same stop controls and shows the outcome from the run's events", async () => {
    const { fixture, el, show } = await renderRemote(box);
    expect(q(el, "blocked")).toBeNull();
    expect(button(el, "stop-after").disabled).toBe(false);
    q(el, "stop-after")!.click();
    await show();
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({
        machine: "box",
        request: { type: "run.stop", when: "after-task" },
      }),
    );
    fixture.componentRef.setInput(
      "run",
      groupRun({ commands: [{ command: "c1", status: "applied" }] }, "box"),
    );
    await show();
    expect(outcomeText(el)).toBe("Stop after this task: applied");
  });

  it("disables the stop controls with the reason once the server is too old", async () => {
    tauri.answer("deliver_run_command", () => {
      throw "unknown_method";
    });
    const { el, show } = await renderRemote(box);
    q(el, "stop-after")!.click();
    await show();
    expect(button(el, "stop-after").disabled).toBe(true);
    expect(button(el, "stop-now").disabled).toBe(true);
    expect(q(el, "blocked")!.textContent).toContain("too old for run commands");
    expect(q(el, "outcome")).toBeNull();
  });

  it("keeps the typed answer when the server is too old for it", async () => {
    tauri.answer("deliver_run_command", () => {
      throw "unknown_method";
    });
    const att = groupRun().status.attentions[0]!;
    const { el, show } = await renderRemote(box, att);
    const input = q(el, "answer-text") as HTMLInputElement;
    input.value = "yes";
    input.dispatchEvent(new Event("input"));
    q(el, "answer-send")!.click();
    await show();
    expect(input.value).toBe("yes");
    expect(input.readOnly).toBe(true);
    expect(button(el, "answer-send").disabled).toBe(true);
    expect(q(el, "blocked")!.textContent).toContain("too old for run commands");
  });

  it("disables the controls with the reason while the machine is offline", async () => {
    const { el } = await renderRemote({
      ...box,
      state: "offline",
      error: "timed out",
    });
    expect(button(el, "stop-after").disabled).toBe(true);
    expect(q(el, "blocked")!.textContent).toContain("box is offline: timed out");
  });
});
