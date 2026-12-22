// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentQuestion } from "../core/agent-question";
import { Machines } from "../core/machines";
import type { Snapshot, Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { CloudRuns } from "../deliver/cloud-runs";
import { AgentBoard } from "./agent-board";
import { AgentTerminalDialog } from "./agent-terminal-dialog";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

const PERMISSION: AgentQuestion = {
  id: "q-1",
  kind: "permission",
  text: "Bash: cargo test",
  choices: ["allow once", "deny"],
};
const COLOR: AgentQuestion = {
  id: "q-2",
  kind: "question",
  text: "Which color?",
  choices: ["red", "Dark blue"],
};

const asking = (question?: AgentQuestion, extra: Partial<Terminal> = {}): Snapshot => ({
  spaces: [{ space_id: "s1", label: "api", number: 1, agent_status: "blocked" }],
  tabs: [{ tab_id: "tab1", space_id: "s1", label: "tab", number: 1, agent_status: "blocked" }],
  terminals: [
    {
      terminal_id: "t1",
      tab_id: "tab1",
      space_id: "s1",
      agent: "claude",
      hook_agent: "claude",
      agent_status: "blocked",
      agent_status_since: 100,
      agent_message: "Claude needs your permission",
      ...(question ? { agent_question: question } : {}),
      ...extra,
    },
  ],
});

const BOX = { name: "box", ssh: "box", reposDir: "~/src", state: "connected", serverVersion: "1" };

describe("AgentBoard answers", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });
  beforeEach(() => {
    tauri.reset();
    localStorage.clear();
    document.body.replaceChildren();
  });

  /** The board on the real store: `local` and `remote` are what the servers answer now. */
  const setup = async (servers: { local: Snapshot; remote?: Snapshot }) => {
    TestBed.resetTestingModule();
    tauri.answer("snapshot", () => servers.local);
    tauri.answer("list_machines", () => (servers.remote ? [BOX] : []));
    tauri.answer("machine_snapshot", () => servers.remote);
    TestBed.configureTestingModule({
      providers: [{ provide: CloudRuns, useValue: { repos: signal([]) } }],
    });
    TestBed.overrideComponent(AgentTerminalDialog, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        imports: [],
        template: "<dialog></dialog>",
      },
    });
    TestBed.overrideComponent(AgentBoard, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/agent-board/agent-board.html", "utf8"),
      },
    });
    const fixture = TestBed.createComponent(AgentBoard);
    const el = fixture.nativeElement as HTMLElement;
    document.body.append(el);
    await TestBed.inject(Machines).refresh();
    await TestBed.inject(SpacesStore).refresh();
    await fixture.whenStable();
    const group = () =>
      el.querySelector<HTMLElement>(".board [role=group][aria-label] [role=group]");
    const choices = () => [...(group()?.querySelectorAll("button") ?? [])];
    const labels = () => choices().map((b) => b.textContent?.trim());
    const settle = async () => {
      // The answer, the read of the snapshot after it and the render.
      await vi.waitFor(() => expect(el.querySelector("hx-message")).not.toBeNull());
      await fixture.whenStable();
    };
    return { fixture, el, group, choices, labels, settle };
  };

  const answers = () => tauri.calls("agent_answer");
  const click = (buttons: HTMLElement[], label: string) =>
    buttons.find((b) => b.textContent?.trim() === label)!.click();

  it("offers a permission as Allow once and Deny and shows the whole call", async () => {
    const { el, group, labels } = await setup({ local: asking(PERMISSION) });
    expect(labels()).toEqual(["Allow once", "Deny"]);
    expect(group()?.getAttribute("aria-label")).toBe("Bash: cargo test");
    expect(el.querySelector("[role=note]")?.textContent).toContain("Bash: cargo test");
    expect(el.querySelector("button button")).toBeNull();
  });

  it("offers the labels of a question and answers with its id and choice, without opening the card", async () => {
    const servers = { local: asking(COLOR) };
    const { el, labels, choices, settle } = await setup(servers);
    expect(labels()).toEqual(["red", "Dark blue"]);
    tauri.answer("agent_answer", () => {
      servers.local = asking();
      return { answered: true };
    });
    click(choices(), "Dark blue");
    await settle();
    expect(answers()).toEqual([{ target: "t1", questionId: "q-2", choice: "Dark blue" }]);
    expect(el.querySelector("dialog")).toBeNull();
    expect(labels()).toEqual([]);
    expect(el.querySelector("hx-message")?.textContent).toContain("Answered: Dark blue");
  });

  it("sends the server's choice, not the label of the button", async () => {
    const { choices, settle } = await setup({ local: asking(PERMISSION) });
    tauri.answer("agent_answer", () => ({ answered: true }));
    click(choices(), "Allow once");
    await settle();
    expect(answers()).toEqual([{ target: "t1", questionId: "q-1", choice: "allow once" }]);
  });

  it("sends nothing on a second click while an answer is on its way, nor after it", async () => {
    // The snapshot still has the question after the answer.
    const { fixture, choices, labels, settle } = await setup({ local: asking(PERMISSION) });
    let finish: (result: unknown) => void = () => undefined;
    tauri.answer("agent_answer", () => new Promise((resolve) => (finish = resolve)));
    const [allow, deny] = choices();
    allow.click();
    deny.click();
    await fixture.whenStable();
    expect(choices().map((b) => b.disabled)).toEqual([true, true]);
    finish({ answered: true });
    await settle();
    expect(labels()).toEqual([]);
    expect(answers()).toHaveLength(1);
  });

  it("shows a stale refusal and the question that is open now", async () => {
    const servers = { local: asking(PERMISSION) };
    const { el, choices, labels, settle } = await setup(servers);
    tauri.answer("agent_answer", () => {
      servers.local = asking(COLOR, { agent_status_since: 200 });
      return { answered: false, refused: "stale" };
    });
    click(choices(), "Allow once");
    await settle();
    await vi.waitFor(() => expect(labels()).toEqual(["red", "Dark blue"]));
    expect(el.querySelector("hx-message")?.textContent).toContain("no longer open");
    expect(el.querySelector("[role=note]")?.textContent).toContain("Which color?");
    tauri.answer("agent_answer", () => ({ answered: true }));
    click(choices(), "red");
    await vi.waitFor(() =>
      expect(answers()[1]).toEqual({ target: "t1", questionId: "q-2", choice: "red" }),
    );
  });

  it.each([
    ["draft", "typed into the terminal"],
    ["no_agent", "No agent runs"],
  ])("shows a %s refusal and keeps the question", async (refused, text) => {
    const { el, choices, labels, settle } = await setup({ local: asking(PERMISSION) });
    tauri.answer("agent_answer", () => ({ answered: false, refused }));
    click(choices(), "Deny");
    await settle();
    expect(el.querySelector("hx-message")?.textContent).toContain(text);
    expect(labels()).toEqual(["Allow once", "Deny"]);
  });

  it("drops the message once the agent moves on", async () => {
    const servers = { local: asking(PERMISSION) };
    const { fixture, el, choices, settle } = await setup(servers);
    tauri.answer("agent_answer", () => ({ answered: false, refused: "draft" }));
    click(choices(), "Deny");
    await settle();
    servers.local = asking(undefined, { agent_status: "working", agent_status_since: 300 });
    await TestBed.inject(SpacesStore).refresh();
    await fixture.whenStable();
    expect(el.querySelector("hx-message")).toBeNull();
  });

  it("keeps the text of a blocked agent without a reported question and offers no buttons", async () => {
    const { el, labels } = await setup({ local: asking() });
    expect(labels()).toEqual([]);
    expect(el.querySelector("[role=note]")?.textContent).toContain("Claude needs your permission");
  });

  it("offers nothing for a question whose text hides characters", async () => {
    const { labels } = await setup({ local: asking({ ...PERMISSION, text: "Bash: \u202Els" }) });
    expect(labels()).toEqual([]);
  });

  it("answers an agent of a machine by its qualified id and says when its server is too old", async () => {
    const empty: Snapshot = { spaces: [], tabs: [], terminals: [] };
    const { el, choices, settle } = await setup({ local: empty, remote: asking(PERMISSION) });
    await vi.waitFor(() => expect(choices()).toHaveLength(2));
    tauri.answer("agent_answer", () => {
      throw "unknown_method";
    });
    click(choices(), "Deny");
    await settle();
    expect(answers()).toEqual([{ target: "box::t1", questionId: "q-1", choice: "deny" }]);
    expect(el.querySelector("hx-message")?.textContent).toContain("The server on box is too old");
  });

  it("reaches the choices with the arrow keys and leaves the focus on the card", async () => {
    const { el, choices, settle } = await setup({ local: asking(PERMISSION) });
    tauri.answer("agent_answer", () => ({ answered: true }));
    const card = el.querySelector<HTMLElement>("button.card")!;
    const right = () =>
      document.activeElement!.dispatchEvent(
        new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
      );
    card.focus();
    right();
    expect(document.activeElement).toBe(choices()[0]);
    right();
    expect(document.activeElement).toBe(choices()[1]);
    choices()[1].click();
    await settle();
    expect(document.activeElement).toBe(card);
  });
});
