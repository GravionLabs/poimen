// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { ChangeDetectionStrategy, Component, Input, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { AgentSeen } from "../core/agent-seen";
import { CloudRuns, type CloudRepo, type CloudRun } from "../deliver/cloud-runs";
import type { AgentStatus, SpaceNode, Snapshot, Terminal } from "../core/snapshot";
import type { AgentBoardChips } from "../core/agent-board-chips";
import { SpacesStore } from "../core/spaces-store";
import { UiState } from "../core/ui-state";
import { TauriBridge } from "../core/tauri";
import { HxButton } from "@gravionlabs/helix-ui";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { dialogOf, expectFocusInside, press } from "../ui/dialog-shell/dialog-contract";
import { AgentBoard } from "./agent-board";
import { AgentTerminalDialog } from "./agent-terminal-dialog";

@Component({
  selector: "app-terminal-view",
  template: "",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
class StubTerminalView {
  @Input() pane?: Terminal;
  @Input() wanted = "observe";
}

const pane = (id: string, status: AgentStatus, extra: Partial<Terminal> = {}): Terminal =>
  ({
    terminal_id: id,
    tab_id: "tab1",
    space_id: "s1",
    hook_agent: "claude",
    agent_status: status,
    label: id,
    ...extra,
  }) as Terminal;

const snapshotOf = (...terminals: Terminal[]): Snapshot => ({
  spaces: [{ space_id: "s1", label: "api", number: 1, agent_status: "idle" }],
  tabs: [
    {
      tab_id: "tab1",
      space_id: "s1",
      label: "tab",
      number: 1,
      agent_status: "idle",
    },
  ],
  terminals,
});

describe("AgentBoard", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  const acknowledge = vi.fn();
  const openUrl = vi.fn(() => Promise.resolve());
  const setup = (snapshot: Snapshot, nodes: SpaceNode[] = [], cloud: CloudRepo[] = []) => {
    TestBed.resetTestingModule();
    acknowledge.mockClear();
    openUrl.mockClear();
    const all = signal(snapshot);
    const spaces = signal(nodes);
    let deliver: (raw: unknown) => void = () => undefined;
    const watched: string[] = [];
    const bridge = {
      openUrl,
      listen: (_event: string, handler: (raw: unknown) => void) => {
        deliver = handler;
        return Promise.resolve(() => undefined);
      },
      invoke: (command: string, args?: { key?: string }) => {
        if (command === "subagents_watch") watched.push(args?.key ?? "");
        return Promise.resolve(true);
      },
    };
    const chips = signal<AgentBoardChips>({
      spaces: [],
      repos: [],
      machines: [],
    });
    const ui = {
      agentBoardChips: chips,
      setAgentBoardChips: (c: AgentBoardChips) => chips.set(c),
    };
    TestBed.configureTestingModule({
      providers: [
        { provide: SpacesStore, useValue: { all, spaces } },
        { provide: UiState, useValue: ui },
        { provide: TauriBridge, useValue: bridge },
        { provide: AgentSeen, useValue: { acknowledge } },
        { provide: CloudRuns, useValue: { repos: signal(cloud) } },
      ],
    });
    TestBed.overrideComponent(AgentTerminalDialog, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        imports: [DialogShell, StubTerminalView, HxButton],
        template: readFileSync("src/app/agent-board/agent-terminal-dialog.html", "utf8"),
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
    const chosen: string[] = [];
    fixture.componentInstance.paneChosen.subscribe((id) => chosen.push(id));
    const el = fixture.nativeElement as HTMLElement;
    document.body.append(el);
    const lane = (name: string) => el.querySelector<HTMLElement>(`.lane-${name}`)!;
    const names = (name: string) =>
      [...lane(name).querySelectorAll(".card-title")].map((n) => n.textContent?.trim());
    return {
      fixture,
      all,
      el,
      lane,
      names,
      chosen,
      deliver: (raw: unknown) => deliver(raw),
      watched,
      chips,
    };
  };

  it("shows the four lanes with a hint in each empty one", async () => {
    const { fixture, el, lane } = setup(snapshotOf());
    await fixture.whenStable();
    expect([...el.querySelectorAll(".lane-title")].map((t) => t.textContent)).toEqual([
      "Needs you",
      "Working",
      "Done",
      "Idle",
    ]);
    for (const name of ["needs", "working", "done", "idle"]) {
      expect(lane(name).querySelector(".hint")?.textContent?.trim()).toBeTruthy();
      expect(lane(name).querySelector(".lane-count")?.textContent?.trim()).toBe("0");
    }
  });

  it("puts each agent in the lane of its status and counts them", async () => {
    const { fixture, lane, names } = setup(
      snapshotOf(
        pane("blocked", "blocked", { agent_message: "Allow Bash?" }),
        pane("run", "working"),
        pane("fresh", "done", { agent_status_since: 100 }),
        pane("looked", "done", { agent_status_since: 100, agent_seen_at: 200 }),
        pane("quiet", "idle"),
      ),
    );
    await fixture.whenStable();
    expect(names("needs")).toEqual(["blocked"]);
    expect(names("working")).toEqual(["run"]);
    expect(names("done")).toEqual(["fresh"]);
    expect(names("idle")).toEqual(["looked", "quiet"]);
    expect(lane("needs").textContent).toContain("Allow Bash?");
    expect(lane("idle").querySelector(".lane-count")?.textContent?.trim()).toBe("2");
    expect(lane("needs").querySelector(".hint")).toBeNull();
  });

  it("shows the verify after the name, a failed one in the warning style", async () => {
    const { fixture, lane } = setup(
      snapshotOf(
        pane("ok", "done", { agent_status_since: 2, verify: { status: "passed" } }),
        pane("bad", "done", { agent_status_since: 1, verify: { status: "failed", exit_code: 3 } }),
        pane("run", "working", { verify: { status: "failed" } }),
      ),
    );
    await fixture.whenStable();
    const marks = [...lane("done").querySelectorAll(".card-title + .verify")].map((m) => [
      m.textContent?.trim(),
      m.classList.contains("warning"),
    ]);
    expect(marks).toEqual([
      ["verify passed", false],
      ["verify failed (exit 3)", true],
    ]);
    expect(lane("working").textContent).not.toContain("verify");
  });

  it("leaves shells out and sorts a lane newest entry first", async () => {
    const { fixture, names } = setup(
      snapshotOf(
        pane("old", "working", { agent_status_since: 100 }),
        pane("new", "working", { agent_status_since: 300 }),
        pane("shell", "working", {
          hook_agent: undefined,
          agent_status_since: 900,
        }),
      ),
    );
    await fixture.whenStable();
    expect(names("working")).toEqual(["new", "old"]);
  });

  it("moves a done card to Idle when the snapshot carries the acknowledgement", async () => {
    const { fixture, all, names } = setup(
      snapshotOf(pane("a", "done", { agent_status_since: 100 })),
    );
    await fixture.whenStable();
    expect(names("done")).toEqual(["a"]);
    all.set(snapshotOf(pane("a", "done", { agent_status_since: 100, agent_seen_at: 150 })));
    await fixture.whenStable();
    expect(names("done")).toEqual([]);
    expect(names("idle")).toEqual(["a"]);
  });

  const button = (el: HTMLElement, text: string) =>
    [...dialogOf(el).querySelectorAll("button")].find((b) => b.textContent?.trim() === text);

  it("opens a dialog with the terminal, observing, and counts it as seen", async () => {
    const { fixture, el, chosen } = setup(snapshotOf(pane("a", "done", { agent_status_since: 1 })));
    await fixture.whenStable();
    el.querySelector<HTMLButtonElement>(".card")!.click();
    await fixture.whenStable();
    expect(dialogOf(el).querySelector("app-terminal-view")).not.toBeNull();
    expect(acknowledge).toHaveBeenCalledWith(expect.objectContaining({ terminal_id: "a" }));
    expect(chosen).toEqual([]);
    expect(button(el, "Take control")).toBeDefined();
  });

  it("takes control only after the explicit action", async () => {
    const { fixture, el } = setup(snapshotOf(pane("a", "working")));
    await fixture.whenStable();
    el.querySelector<HTMLButtonElement>(".card")!.click();
    await fixture.whenStable();
    const wanted = () =>
      fixture.debugElement.query((d) => d.name === "app-terminal-view").componentInstance.wanted;
    expect(wanted()).toBe("observe");
    button(el, "Take control")!.click();
    await fixture.whenStable();
    expect(wanted()).toBe("control");
    expect(button(el, "Take control")).toBeUndefined();
  });

  it("closes the dialog without ending the terminal", async () => {
    const { fixture, el, chosen } = setup(snapshotOf(pane("a", "working")));
    await fixture.whenStable();
    el.querySelector<HTMLButtonElement>(".card")!.click();
    await fixture.whenStable();
    button(el, "Close")!.click();
    await fixture.whenStable();
    expect(el.querySelector("dialog")).toBeNull();
    expect(chosen).toEqual([]);
  });

  it("opens the tab of the pane from the dialog", async () => {
    const { fixture, el, chosen } = setup(snapshotOf(pane("a", "working")));
    await fixture.whenStable();
    el.querySelector<HTMLButtonElement>(".card")!.click();
    await fixture.whenStable();
    button(el, "Open tab")!.click();
    await fixture.whenStable();
    expect(chosen).toEqual(["a"]);
    expect(el.querySelector("dialog")).toBeNull();
  });

  it("closes the dialog on Escape", async () => {
    const { fixture, el } = setup(snapshotOf(pane("a", "working")));
    await fixture.whenStable();
    el.querySelector<HTMLButtonElement>(".card")!.click();
    await fixture.whenStable();
    press("Escape");
    await fixture.whenStable();
    expect(el.querySelector("dialog")).toBeNull();
  });

  const openFromCard = async (snapshot: Snapshot) => {
    const ctx = setup(snapshot);
    await ctx.fixture.whenStable();
    const card = ctx.el.querySelector<HTMLButtonElement>(".card")!;
    card.focus();
    expect(document.activeElement).toBe(card);
    card.click();
    await ctx.fixture.whenStable();
    return { ...ctx, card };
  };

  it("moves the focus into the dialog when it opens", async () => {
    const { el } = await openFromCard(snapshotOf(pane("a", "working")));
    expectFocusInside(el);
  });

  it.each([
    ["Escape", () => void press("Escape")],
    ["Close", (el: HTMLElement) => button(el, "Close")!.click()],
    ["Open tab", (el: HTMLElement) => button(el, "Open tab")!.click()],
  ])("gives the focus back to the card after %s", async (_name, close) => {
    const { fixture, el, card } = await openFromCard(snapshotOf(pane("a", "working")));
    close(el);
    await fixture.whenStable();
    expect(el.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(card);
  });

  const main = (key: string, last_prompt?: string, last_message?: string) => ({
    key,
    session: "sess-1",
    update: {
      kind: "main",
      calls: [],
      tools: 0,
      usage: [],
      last_prompt,
      last_message,
    },
  });

  it("shows the last prompt and answer of a card with a transcript", async () => {
    const { fixture, el, deliver, watched } = setup(
      snapshotOf(
        pane("a", "working", {
          agent: "claude",
          agent_session: { value: "sess-1" },
          agent_message: "Running tests",
        }),
      ),
    );
    await fixture.whenStable();
    expect(watched).toEqual(["glance-a"]);
    deliver(main("glance-a", "Fix the\nbuild", "Done.\nAll green."));
    await fixture.whenStable();
    expect(el.querySelector(".card-prompt")?.textContent?.trim()).toBe("You: Fix the build");
    expect(el.querySelector(".card-answer")?.textContent?.trim()).toBe("Done. All green.");
    expect(el.querySelector(".card-message")).toBeNull();
  });

  it("shows the status text of a card without a transcript", async () => {
    const { fixture, el, watched } = setup(
      snapshotOf(pane("a", "working", { agent_message: "Running tests" })),
    );
    await fixture.whenStable();
    expect(watched).toEqual([]);
    expect(el.querySelector(".card-prompt")).toBeNull();
    expect(el.querySelector(".card-message")?.textContent?.trim()).toBe("Running tests");
  });

  it("puts an open question in a box of its own", async () => {
    const { fixture, el, lane } = setup(
      snapshotOf(pane("a", "blocked", { agent_message: "Allow Bash?" })),
    );
    await fixture.whenStable();
    expect(lane("needs").querySelector(".card-question")?.textContent).toContain("Allow Bash?");
    expect(el.querySelector(".card-message")).toBeNull();
  });

  it("shows the machine, repository, branch and pull request in the footer", async () => {
    const remote = pane("m::t", "working", {
      machine: "box",
      space_id: "m::s",
    });
    const local = pane("l", "working", { agent_status_since: 1 });
    const snapshot: Snapshot = {
      spaces: [
        { space_id: "s1", label: "api", number: 1, agent_status: "idle" },
        {
          space_id: "m::s",
          label: "web",
          number: 2,
          agent_status: "idle",
          machine: "box",
        },
      ],
      tabs: [
        {
          tab_id: "tab1",
          space_id: "s1",
          label: "tab",
          number: 1,
          agent_status: "idle",
        },
      ],
      terminals: [local, remote],
    };
    const node = {
      workspace: snapshot.spaces[0],
      repo: {
        branch: "feat/x",
        worktree: true,
        common_dir: "/src/poimen/.git",
      },
      rows: [
        {
          pane: local,
          branch: "feat/x",
          worktree: true,
          pr: {
            number: 7,
            title: "T",
            url: "u",
            state: "open",
            isDraft: false,
            checks: { state: "none" },
          },
        },
      ],
    } as unknown as SpaceNode;
    const { fixture, el } = setup(snapshot, [node]);
    await fixture.whenStable();
    const foots = [...el.querySelectorAll(".card-foot")].map((f) =>
      f.textContent?.replace(/\s+/g, " ").trim(),
    );
    expect(foots[0]).toContain("poimen");
    expect(foots[0]).toContain("local");
    expect(foots[0]).toContain("feat/x (worktree)");
    expect(foots[0]).toContain("#7");
    expect(foots[1]).toContain("box");
    expect(foots[1]).not.toContain("#");
  });

  it("makes the name of an unseen finished agent bold", async () => {
    const { fixture, el } = setup(snapshotOf(pane("a", "done", { agent_status_since: 100 })));
    await fixture.whenStable();
    expect(el.querySelector(".card-title")?.classList.contains("unseen")).toBe(true);
  });

  it("searches the cards and says when nothing matches", async () => {
    const { fixture, el, names } = setup(
      snapshotOf(
        pane("t1", "working", { label: "alpha" }),
        pane("t2", "working", { label: "beta" }),
      ),
    );
    await fixture.whenStable();
    const input = el.querySelector<HTMLInputElement>("input[type=search]")!;
    input.value = "alph";
    input.dispatchEvent(new Event("input"));
    await fixture.whenStable();
    expect(names("working")).toEqual(["alpha"]);
    input.value = "zzz";
    input.dispatchEvent(new Event("input"));
    await fixture.whenStable();
    expect(el.querySelector(".lane-working .hint")?.textContent).toContain("No agent matches");
  });

  it("filters by a space chip and clears it", async () => {
    const { fixture, el, names, chips } = setup(
      snapshotOf(pane("t1", "working", { label: "alpha" })),
    );
    await fixture.whenStable();
    const chip = el.querySelector<HTMLButtonElement>(".tools [role=group] button")!;
    expect(chip.getAttribute("aria-pressed")).toBe("false");
    chip.click();
    await fixture.whenStable();
    expect(chips().spaces).toEqual(["api"]);
    expect(chip.getAttribute("aria-pressed")).toBe("true");
    expect(names("working")).toEqual(["alpha"]);
    [...el.querySelectorAll<HTMLButtonElement>("button")]
      .find((b) => b.textContent?.trim() === "Clear")!
      .click();
    await fixture.whenStable();
    expect(chips().spaces).toEqual([]);
  });

  it("names each filter group with visible text", async () => {
    const node = {
      workspace: {
        space_id: "s1",
        label: "api",
        number: 1,
        agent_status: "idle",
      },
      repo: { branch: "main", worktree: false, common_dir: "/src/api/.git" },
      rows: [{ pane: pane("t1", "working"), branch: "main", worktree: false }],
    } as unknown as SpaceNode;
    const { fixture, el } = setup(snapshotOf(pane("t1", "working")), [node]);
    await fixture.whenStable();
    const groups = [...el.querySelectorAll(".tools [role=group]")].map((group) => {
      const name = group.querySelector(`[id="${group.getAttribute("aria-labelledby")}"]`)!;
      expect(name.classList.contains("sr-only")).toBe(false);
      const values = [...group.querySelectorAll("button")].map((b) => b.textContent?.trim());
      return [name.textContent, values];
    });
    expect(groups).toEqual([
      ["Space", ["api"]],
      ["Repository", ["api"]],
      ["Machine", ["local"]],
    ]);
  });

  it("shows how long a Working card has had no update", async () => {
    const { fixture, lane } = setup(
      snapshotOf(
        pane("t1", "working", {
          agent_reported_at: Date.now() - 17 * 60_000,
          agent_silent_since: Date.now() - 7 * 60_000,
        }),
      ),
    );
    await fixture.whenStable();
    expect(lane("working").querySelector(".card-stale")?.textContent).toContain(
      "no update for 17 min",
    );
  });

  const cloudRun = (id: number, extra: Partial<CloudRun> = {}): CloudRun => ({
    id,
    attempt: 1,
    workflow: "triage",
    engine: "claude",
    event: "issue_comment",
    actor: "octocat",
    state: "running",
    startedAt: new Date(Date.now() - 60_000).toISOString(),
    durationSecs: null,
    url: `https://github.com/acme/web/actions/runs/${id}`,
    detail: null,
    ...extra,
  });
  const cloudRepo = (...runs: CloudRun[]): CloudRepo => ({
    key: "github.com/acme/web",
    name: "acme/web",
    root: "/src/web",
    error: null,
    runs,
  });

  it("shows a cloud run as a card marked cloud with workflow, repository, trigger, actor and state", async () => {
    const { fixture, lane } = setup(snapshotOf(), [], [cloudRepo(cloudRun(1))]);
    await fixture.whenStable();
    const card = lane("working").querySelector(".card")!;
    const text = card.textContent!.replace(/\s+/g, " ");
    for (const part of ["triage", "cloud", "web", "issue_comment", "octocat", "running", "local"]) {
      expect(text).toContain(part);
    }
    expect(lane("working").querySelector(".lane-count")?.textContent?.trim()).toBe("1");
  });

  it("opens the Actions run of a cloud card, without a terminal or a seen call", async () => {
    const { fixture, el } = setup(snapshotOf(), [], [cloudRepo(cloudRun(1))]);
    await fixture.whenStable();
    el.querySelector<HTMLButtonElement>(".card")!.click();
    await fixture.whenStable();
    expect(openUrl.mock.calls).toEqual([["https://github.com/acme/web/actions/runs/1"]]);
    expect(el.querySelector("dialog")).toBeNull();
    expect(acknowledge).not.toHaveBeenCalled();
  });

  it("applies the search and the chips to cloud cards", async () => {
    const { fixture, el, names, chips } = setup(
      snapshotOf(pane("alpha", "working")),
      [],
      [cloudRepo(cloudRun(1))],
    );
    await fixture.whenStable();
    expect(names("working")).toEqual(["triage", "alpha"]);
    const chip = (name: string) =>
      [...el.querySelectorAll<HTMLButtonElement>(".tools [role=group] button")].find(
        (b) => b.textContent?.trim() === name,
      )!;
    chip("web").click();
    await fixture.whenStable();
    expect(chips().repos).toEqual(["web"]);
    expect(names("working")).toEqual(["triage"]);
    chip("web").click();
    chip("local").click();
    await fixture.whenStable();
    expect(names("working")).toEqual(["triage", "alpha"]);
    const input = el.querySelector<HTMLInputElement>("input[type=search]")!;
    input.value = "octocat";
    input.dispatchEvent(new Event("input"));
    await fixture.whenStable();
    expect(names("working")).toEqual(["triage"]);
  });
});
