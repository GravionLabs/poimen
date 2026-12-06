// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SpacesStore } from "../core/spaces-store";
import { PaneActions } from "../core/pane-actions";
import { TauriBridge } from "../core/tauri";
import { SettingsStore } from "../core/settings";
import { PaneDialog } from "./pane-dialog";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { choose, optionLabels, shown } from "../../testing/select";

async function setup(
  harnesses: unknown[] = [],
  ask: (a: PaneActions) => void = (a) => a.askStartAgent("p1"),
) {
  const store = {
    pane: (id: string) => (id === "p9" ? { terminal_id: "p9" } : undefined),
    snapshot: () => ({ tabs: [], spaces: [], terminals: [] }),
    refresh: vi.fn(async () => undefined),
  };
  const bridge = {
    invoke: vi.fn(async (command: string): Promise<unknown> =>
      command === "get_harnesses" ? harnesses : undefined,
    ),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpacesStore, useValue: store },
    ],
  });
  TestBed.overrideComponent(PaneDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/pane-dialog/pane-dialog.html", "utf8"),
    },
  });
  const actions = TestBed.inject(PaneActions);
  const fixture = TestBed.createComponent(PaneDialog);
  ask(actions);
  fixture.detectChanges();
  await fixture.whenStable();
  fixture.detectChanges();
  const root = fixture.nativeElement as HTMLElement;
  return { bridge, root, actions, fixture };
}

describe("PaneDialog start agent (#410)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("offers only the kinds with hooks", async () => {
    const { root, fixture } = await setup();
    const kind = root.querySelector('hx-select[name="kind"]')!;
    expect(shown(kind)).toBe("claude");
    expect(await optionLabels(kind, () => fixture.detectChanges())).toEqual([
      "claude",
      "copilot",
      "gemini",
      "codex",
      "opencode",
    ]);
  });

  it("starts a harness without hooks with its own program and arguments, not its id", async () => {
    const { bridge, root, fixture } = await setup([
      { id: "aider", command: ["aider-bin", "--no-auto-commits"], available: true },
    ]);
    const form = root.querySelector<HTMLFormElement>("form:has(hx-select[name='kind'])")!;
    const kind = form.querySelector("hx-select[name='kind']")!;
    await choose(kind, "aider (no status)", () => fixture.detectChanges());
    expect(shown(kind)).toBe("aider (no status)");
    form.querySelector<HTMLInputElement>("[name='args']")!.value = "--yes";
    form.requestSubmit();
    await vi.waitFor(() =>
      expect(bridge.invoke).toHaveBeenCalledWith("agent_start", {
        terminalId: "p1",
        kind: "aider-bin",
        name: null,
        args: ["--no-auto-commits", "--yes"],
      }),
    );
  });

  /** Settings with two `claude` accounts (#1351), then `ask`. */
  const withAccounts = (ask: (a: PaneActions) => void) => (a: PaneActions) => {
    const accounts = [
      { agent: "claude", name: "work", dir: "~/.claude-work" },
      { agent: "claude", name: "home", dir: "/opt/c" },
    ];
    (TestBed.inject(SettingsStore) as unknown as { apply(raw: unknown): void }).apply({ accounts });
    ask(a);
  };

  it("start agent: offers the accounts of the agent and starts with the picked one (#1351)", async () => {
    const { bridge, root, fixture } = await setup(
      [],
      withAccounts((a) => a.askStartAgent("p1")),
    );
    const account = root.querySelector("hx-select[name='account']")!;
    expect(shown(account)).toBe("Default");
    expect(await optionLabels(account, () => fixture.detectChanges())).toEqual([
      "Default",
      "work (~/.claude-work)",
      "home (/opt/c)",
    ]);
    await choose(account, "work (~/.claude-work)", () => fixture.detectChanges());
    root.querySelector<HTMLFormElement>("form")!.requestSubmit();
    await vi.waitFor(() =>
      expect(bridge.invoke).toHaveBeenCalledWith("agent_start", {
        terminalId: "p1",
        kind: "claude",
        name: null,
        args: [],
        account: { agent: "claude", name: "work" },
      }),
    );
  });

  it("start agent: an agent without accounts has no account field (#1351)", async () => {
    const { root, fixture } = await setup(
      [],
      withAccounts((a) => a.askStartAgent("p1")),
    );
    await choose(root.querySelector("hx-select[name='kind']")!, "copilot", () =>
      fixture.detectChanges(),
    );
    expect(root.querySelector("hx-select[name='account']")).toBeNull();
  });

  it("new pane: the account select follows the type and the default starts without one (#1351)", async () => {
    const { root, bridge, fixture } = await setup(
      [{ id: "claude", command: ["claude"], available: true }],
      withAccounts((a) => a.askNew("w1")),
    );
    expect(root.querySelector("hx-select[name='account']")).toBeNull();
    bridge.invoke.mockImplementation(async (command: string): Promise<unknown> =>
      command === "terminal_create" ? "p9" : undefined,
    );
    root.querySelectorAll<HTMLInputElement>("input[name='type']")[1]!.click();
    fixture.detectChanges();
    expect(shown(root.querySelector("hx-select[name='account']")!)).toBe("Default");
    root.querySelector<HTMLFormElement>("form")!.requestSubmit();
    await vi.waitFor(() =>
      expect(bridge.invoke).toHaveBeenCalledWith("agent_start", {
        terminalId: "p9",
        kind: "claude",
        name: null,
        args: [],
      }),
    );
  });

  it("start agent: the first field has the focus, Escape cancels and the focus goes back", async () => {
    const opener = focusOpener();
    const { root, actions, fixture } = await setup();
    expectFocusInside(root);
    expect(document.activeElement?.closest("hx-select")?.getAttribute("name")).toBe("kind");
    press("Escape");
    fixture.detectChanges();
    expect(actions.dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("new pane: the type has the focus, Terminal is the default and Enter creates it (#1049)", async () => {
    const { root, bridge } = await setup([], (a) => a.askNew("w1"));
    expectFocusInside(root);
    expect(root.querySelector("input[name='directory'], input[type='text']")).toBeNull();
    const checked = root.querySelector<HTMLInputElement>("input[name='type']:checked");
    expect(checked?.value).toBe("terminal");
    root.querySelector<HTMLFormElement>("form")!.requestSubmit();
    await vi.waitFor(() =>
      expect(bridge.invoke).toHaveBeenCalledWith("terminal_create", {
        spaceId: "w1",
        cwd: null,
      }),
    );
    expect(bridge.invoke).not.toHaveBeenCalledWith("agent_start", expect.anything());
  });

  it("new pane: a space without installed agents offers only Terminal", async () => {
    const { root } = await setup([{ id: "claude", command: ["claude"], available: false }], (a) =>
      a.askNew("w1"),
    );
    const types = [...root.querySelectorAll<HTMLInputElement>("input[name='type']")];
    expect(types.map((t) => t.value)).toEqual(["terminal"]);
  });

  it("new pane: an agent type starts the agent in the new pane", async () => {
    const { root, bridge, fixture } = await setup(
      [
        { id: "claude", command: ["claude"], available: true },
        {
          id: "aider",
          command: ["aider-bin", "--no-auto-commits"],
          available: true,
        },
        { id: "gemini", command: ["gemini"], available: false },
      ],
      (a) => a.askNew("w1"),
    );
    const types = [...root.querySelectorAll<HTMLInputElement>("input[name='type']")];
    expect(types.map((t) => t.value)).toEqual(["terminal", "claude", "aider"]);
    bridge.invoke.mockImplementation(async (command: string): Promise<unknown> =>
      command === "terminal_create" ? "p9" : undefined,
    );
    types[2]!.checked = true;
    root.querySelector<HTMLFormElement>("form")!.requestSubmit();
    await vi.waitFor(() =>
      expect(bridge.invoke).toHaveBeenCalledWith("agent_start", {
        terminalId: "p9",
        kind: "aider-bin",
        name: null,
        args: ["--no-auto-commits"],
      }),
    );
    fixture.detectChanges();
  });

  it("new pane: each type is a row with its icon, name and what it starts (#1185)", async () => {
    const { root } = await setup(
      [
        { id: "claude", command: ["claude"], available: true },
        { id: "aider", command: ["aider-bin", "--no-auto-commits"], available: true },
      ],
      (a) => a.askNew("w1"),
    );
    const rows = [...root.querySelectorAll<HTMLElement>("label.type")];
    expect(rows.map((r) => r.querySelector(".name")?.textContent)).toEqual([
      "Terminal",
      "claude",
      "aider",
    ]);
    expect(rows.map((r) => r.querySelector(".detail")?.textContent)).toEqual([
      "Shell in the space's directory",
      "claude",
      "aider-bin --no-auto-commits (no status)",
    ]);
    expect(rows.every((r) => r.querySelector("app-icon") && r.querySelector("input"))).toBe(true);
    expect(root.querySelector("legend")?.textContent).toBe("Type");
    expect(root.querySelector("legend")?.classList.contains("sr-only")).toBe(true);
  });

  it("new pane: choosing a radio changes the selected row (arrow keys move it natively)", async () => {
    const { root } = await setup([{ id: "claude", command: ["claude"], available: true }], (a) =>
      a.askNew("w1"),
    );
    const radios = [...root.querySelectorAll<HTMLInputElement>("input[name='type']")];
    expect(radios.map((r) => r.checked)).toEqual([true, false]);
    radios[1]!.click();
    expect(radios.map((r) => r.checked)).toEqual([false, true]);
    expect(root.querySelector("input[name='type']:checked")?.getAttribute("value")).toBe("claude");
  });

  it("new pane: a double click on a row creates the pane (#1185)", async () => {
    const { root, bridge } = await setup(
      [{ id: "claude", command: ["claude"], available: true }],
      (a) => a.askNew("w1"),
    );
    bridge.invoke.mockImplementation(async (command: string): Promise<unknown> =>
      command === "terminal_create" ? "p9" : undefined,
    );
    const row = root.querySelectorAll<HTMLElement>("label.type")[1]!;
    row.querySelector<HTMLInputElement>("input")!.click();
    row.querySelector(".name")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await vi.waitFor(() =>
      expect(bridge.invoke).toHaveBeenCalledWith(
        "agent_start",
        expect.objectContaining({ kind: "claude" }),
      ),
    );
  });

  it("new pane: Escape cancels and the focus goes back (#1185)", async () => {
    const opener = focusOpener();
    const { root, actions, fixture } = await setup([], (a) => a.askNew("w1"));
    expectFocusInside(root);
    press("Escape");
    fixture.detectChanges();
    expect(actions.dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });
});
