// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { ChangeDetectionStrategy, Component, Input, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxButton } from "@gravionlabs/helix-ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Machines } from "../core/machines";
import { qualifyId, type Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { ChatMarkdown } from "./chat-markdown.pipe";
import { ChatTab, OUTDATED_AFTER_MS } from "./chat-tab";

@Component({
  selector: "app-prompt-bar",
  template: "to {{ pane?.terminal_id }}",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
class StubPromptBar {
  @Input() pane?: Terminal;
}

const agent = (id: string, extra: Partial<Terminal> = {}): Terminal =>
  ({
    terminal_id: id,
    tab_id: "tab1",
    space_id: "s1",
    agent: "claude",
    agent_session: { value: "sess" },
    agent_status: "working",
    ...extra,
  }) as Terminal;

const text = (uuid: string, role: "user" | "assistant", value: string) => ({
  uuid,
  role,
  blocks: [{ type: "text", text: value }],
});

async function mount(pane: Terminal, { watching = true, blocked = null as string | null } = {}) {
  let handler: (raw: unknown) => void = () => undefined;
  let key = "";
  const calls: [string, Record<string, unknown> | undefined][] = [];
  const openUrl = vi.fn(async () => undefined);
  const bridge = {
    listen: (_event: string, h: (raw: unknown) => void) => {
      handler = h;
      return Promise.resolve(() => undefined);
    },
    invoke: (command: string, args?: Record<string, unknown>) => {
      calls.push([command, args]);
      if (command === "subagents_watch") key = String(args?.["key"]);
      return Promise.resolve(watching);
    },
    openUrl,
  };
  const panes = signal(new Map([[pane.terminal_id, pane]]));
  TestBed.configureTestingModule({
    providers: [
      { provide: SpacesStore, useValue: { panes } },
      { provide: Machines, useValue: { blockedReason: () => blocked } },
      { provide: TauriBridge, useValue: bridge },
    ],
  });
  TestBed.overrideComponent(ChatTab, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      imports: [ChatMarkdown, HxButton, StubPromptBar],
      template: readFileSync("src/app/chat-tab/chat-tab.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(ChatTab);
  fixture.componentInstance.paneId = pane.terminal_id;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  await settle();
  const send = async (update: Record<string, unknown>) => {
    handler({ key, session: "sess", update });
    await settle();
  };
  const entries = (list: unknown[], truncated = false, fresh = true) =>
    send({ kind: "main_entries", entries: list, fresh, truncated });
  const el: HTMLElement = fixture.nativeElement;
  return { fixture, el, calls, openUrl, panes, send, entries, settle };
}

describe("ChatTab (#1845)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });
  afterEach(() => {
    vi.useRealTimers();
    TestBed.resetTestingModule();
  });

  it("asks for the main messages and sends nothing to the terminal", async () => {
    const { el, calls, fixture } = await mount(agent("t1"));
    expect(calls).toHaveLength(1);
    expect(calls[0]).toMatchObject(["subagents_watch", { terminalId: "t1", mainEntries: true }]);
    expect(el.querySelector("app-prompt-bar")!.textContent).toContain("to t1");
    fixture.destroy();
    expect(calls.map(([c]) => c)).toEqual(["subagents_watch", "subagents_unwatch"]);
  });

  it("shows prompts, Markdown answers, and folded thinking and tool calls", async () => {
    const { el, entries } = await mount(agent("t1"));
    await entries([
      text("a", "user", "**not** bold"),
      {
        uuid: "b",
        role: "assistant",
        blocks: [
          { type: "thinking", text: "hm" },
          { type: "tool_use", id: "u", name: "Bash", input: '{"command":"ls -a"}' },
          { type: "text", text: "**done** <img src=x onerror=alert(1)>" },
        ],
      },
      {
        uuid: "c",
        role: "user",
        blocks: [{ type: "tool_result", tool_use_id: "u", text: "denied", is_error: true }],
      },
    ]);
    expect(el.querySelector(".prompt .text")!.textContent).toBe("**not** bold");
    expect(el.querySelector(".answer strong")!.textContent).toBe("done");
    expect(el.querySelector("[onerror]")).toBeNull();
    const folds = [...el.querySelectorAll("details")];
    expect(folds.map((d) => d.open)).toEqual([false, false]);
    const summary = el.querySelector(".tool summary")!.textContent!;
    expect(summary).toContain("Bash");
    expect(summary).toContain("ls -a");
    expect(summary).toContain("error");
    expect(el.querySelector(".tool .result")!.textContent).toBe("denied");
    expect(el.textContent).not.toContain("Older messages");
  });

  it("appends new messages and says when the start is cut", async () => {
    const { el, entries } = await mount(agent("t1"));
    await entries([text("a", "user", "one")], true);
    await entries([text("b", "assistant", "two")], false, false);
    expect(el.querySelectorAll(".message")).toHaveLength(2);
    expect(el.textContent).toContain("Older messages are not shown.");
  });

  it("follows the end until the user scrolls up, then offers to resume", async () => {
    const { el, entries, settle } = await mount(agent("t1"));
    const box = el.querySelector<HTMLElement>(".scroll")!;
    let height = 500;
    Object.defineProperty(box, "scrollHeight", { get: () => height });
    Object.defineProperty(box, "clientHeight", { get: () => 100 });
    await entries([text("a", "user", "one")]);
    expect(box.scrollTop).toBe(500);

    box.scrollTop = 40;
    box.dispatchEvent(new Event("scroll"));
    await settle();
    height = 700;
    await entries([text("b", "assistant", "two")], false, false);
    expect(box.scrollTop).toBe(40);

    const resume = [...el.querySelectorAll("button")].find((b) =>
      b.textContent!.includes("Resume auto-scroll"),
    )!;
    resume.click();
    await settle();
    expect(box.scrollTop).toBe(700);
    expect(el.textContent).not.toContain("Resume auto-scroll");
  });

  it("shows a blocked agent with a way to its terminal only", async () => {
    const { el, fixture, panes, settle, calls } = await mount(agent("t1"));
    expect(el.querySelector(".blocked")).toBeNull();
    panes.set(new Map([["t1", agent("t1", { agent_status: "blocked" })]]));
    await settle();
    const chosen = vi.fn();
    fixture.componentInstance.paneChosen.subscribe(chosen);
    const banner = el.querySelector(".blocked")!;
    expect(banner.textContent).toContain("blocked");
    expect(banner.querySelectorAll("button")).toHaveLength(1);
    banner.querySelector("button")!.click();
    expect(chosen).toHaveBeenCalledWith("t1");
    expect(calls.map(([c]) => c)).toEqual(["subagents_watch"]);
  });

  it("opens web links in the browser and no other link", async () => {
    const { el, entries, openUrl } = await mount(agent("t1"));
    await entries([text("a", "assistant", "[web](https://example.com/x) [file](/etc/passwd)")]);
    const [web, file] = [...el.querySelectorAll<HTMLAnchorElement>(".answer a")];
    for (const link of [web, file]) {
      const click = new MouseEvent("click", { bubbles: true, cancelable: true });
      link.dispatchEvent(click);
      expect(click.defaultPrevented).toBe(true);
    }
    expect(openUrl.mock.calls).toEqual([["https://example.com/x"]]);
  });

  it("says why there is no transcript", async () => {
    const waiting = await mount(agent("t1"), { watching: false });
    expect(waiting.el.textContent).toContain("Waiting for the agent's transcript to appear.");
    waiting.fixture.destroy();
    TestBed.resetTestingModule();

    const offline = await mount(agent(qualifyId("box", "t1")), { blocked: "box is offline" });
    expect(offline.el.textContent).toContain("The chat is unavailable: box is offline.");
    expect(offline.calls.map(([c]) => c)).not.toContain("subagents_watch");
  });

  const answered = { kind: "main", calls: [], tools: 1, usage: [], last_message: "hi" };

  it("says that a machine's server needs an update when it sends no messages", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { el, send, settle } = await mount(agent(qualifyId("box", "t1")));
    await send(answered);
    expect(el.textContent).not.toContain("needs an update");
    await vi.advanceTimersByTimeAsync(OUTDATED_AFTER_MS);
    await settle();
    expect(el.textContent).toContain("the server of box needs an update");
  });

  it("does not say so when the messages follow, nor for this computer", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const remote = await mount(agent(qualifyId("box", "t1")));
    await remote.send(answered);
    await remote.entries([text("a", "assistant", "hi")]);
    await vi.advanceTimersByTimeAsync(OUTDATED_AFTER_MS);
    await remote.settle();
    expect(remote.el.textContent).not.toContain("needs an update");
    remote.fixture.destroy();
    TestBed.resetTestingModule();

    const local = await mount(agent("t1"));
    await local.send(answered);
    await vi.advanceTimersByTimeAsync(OUTDATED_AFTER_MS);
    await local.settle();
    expect(local.el.textContent).not.toContain("needs an update");
  });
});
