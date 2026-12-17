// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { SettingsStore } from "../core/settings";
import { EditorTabs, SCRIPTS_TAB, spaceTab, tabKind } from "../core/editor-tabs";
import { Machines, type MachineStatus } from "../core/machines";
import type { ScriptList, ScriptRow } from "../core/scripts";
import type { Space, Terminal } from "../core/snapshot";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { ScriptEditor } from "./script-editor";
import { ScriptsView } from "./scripts-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const row = (name: string, more: Partial<ScriptRow> = {}): ScriptRow => ({
  path: `/s/${name}.md`,
  fileName: `${name}.md`,
  name,
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: null,
  inputs: [],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  droppedTools: [],
  ...more,
});

const listOf = (more: Partial<ScriptList> = {}): ScriptList => ({
  projectDir: "/work/app/.agents/scripts",
  projectDirExists: true,
  userDir: "/home/u/.config/agent-scripts/scripts",
  project: [],
  user: [],
  errors: [],
  ...more,
});

const space = (id: string, more: Partial<Space> = {}): Space => ({
  space_id: id,
  label: id,
  number: 1,
  agent_status: "unknown",
  cwd: `/work/${id}`,
  ...more,
});

const spaces = signal<Space[]>([]);
const panes = signal(new Map<string, Terminal>());
/** The answer of `list_machines`. */
let machineList: MachineStatus[] = [];
const box = (more: Partial<MachineStatus> = {}): MachineStatus =>
  ({
    name: "box",
    ssh: "box",
    reposDir: "~/Source/{owner}/{repo}",
    state: "connected",
    serverVersion: "1",
    ...more,
  }) as MachineStatus;

async function render(list: ScriptList = listOf(), focus: string | null = "app") {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => {} } },
      {
        provide: SpacesStore,
        useValue: { all: () => ({ spaces: spaces() }), panes, refresh: async () => undefined },
      },
    ],
  });
  TestBed.overrideComponent(ScriptsView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/scripts/scripts-view.html", "utf8"),
    },
  });
  TestBed.overrideComponent(ScriptEditor, {
    set: { templateUrl: undefined, styleUrl: undefined, template: "" },
  });
  tauri.answer("scripts_list", () => list);
  tauri.answer("scripts_remote_list", () => list);
  tauri.answer("list_machines", () => machineList);
  await TestBed.inject(Machines).refresh();
  const editor = TestBed.inject(EditorTabs);
  if (focus) editor.openSpace(focus);
  TestBed.tick();
  editor.openScripts();
  const fixture = TestBed.createComponent(ScriptsView);
  const el = fixture.nativeElement as HTMLElement;
  const show = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    await Promise.resolve();
    fixture.detectChanges();
  };
  await show();
  return { fixture, editor, el, show };
}

const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const group = (el: HTMLElement, id: "project" | "user") => el.querySelector(`[data-testid=${id}]`)!;
const rows = (el: Element) => [...el.querySelectorAll("[data-testid=script]")];

beforeEach(() => {
  tauri.reset();
  machineList = [];
  spaces.set([space("app"), space("other"), space("box::far", { machine: "box" })]);
});

describe("ScriptsView", () => {
  it("is the tab of its own kind", () => {
    expect(tabKind(SCRIPTS_TAB)).toBe("scripts");
  });

  it("lists project and user scripts in two groups with description, harness and triggers", async () => {
    const { el } = await render(
      listOf({
        project: [
          row("review", {
            description: "Reviews the diff",
            triggers: ["schedule 0 9 * * 1 (UTC)"],
            trust: "trusted",
          }),
        ],
        user: [row("notes", { harness: "copilot" })],
      }),
    );
    const [review] = rows(group(el, "project"));
    expect(text(review.querySelector("[data-testid=title]"))).toBe("review");
    expect(text(review.querySelector("[data-testid=description]"))).toBe("Reviews the diff");
    expect(text(review.querySelector("[data-testid=meta]"))).toBe(
      "claude · triggers: schedule 0 9 * * 1 (UTC)",
    );
    const [notes] = rows(group(el, "user"));
    expect(text(notes.querySelector("[data-testid=meta]"))).toBe("copilot · triggers: none");
    expect(tauri.calls("scripts_list")).toEqual([{ dir: "/work/app" }]);
  });

  it("shows why a user script is hidden", async () => {
    const { el } = await render(
      listOf({ user: [row("a", { hidden: "Hidden: the project script a.md replaces it" })] }),
    );
    expect(text(el.querySelector("[data-testid=hidden-reason]"))).toBe(
      "Hidden: the project script a.md replaces it",
    );
    expect(el.querySelector("[data-testid=title]")?.className).toContain("secondary");
  });

  it("lists an invalid file by its file name with every reason", async () => {
    const { el } = await render(
      listOf({
        project: [
          row("other", {
            fileName: "bad.md",
            errors: ["timeout: too long", "body: empty"],
          }),
          row("good"),
        ],
      }),
    );
    const [bad, good] = rows(group(el, "project"));
    expect(text(bad.querySelector("[data-testid=title]"))).toBe("bad.md");
    expect([...bad.querySelectorAll("[data-testid=reason]")].map(text)).toEqual([
      "timeout: too long",
      "body: empty",
    ]);
    expect(text(good.querySelector("[data-testid=title]"))).toBe("good");
  });

  it("marks a gh-aw workflow, shows its notices, opens no editor and blocks a run that needs an issue", async () => {
    const { el } = await render(
      listOf({
        project: [
          row("review"),
          row("triage", {
            ghAw: true,
            needsEvent: true,
            notices: ["network: the local run has no firewall"],
          }),
        ],
      }),
    );
    const [review, triage] = rows(el);
    expect(review.querySelector("[data-testid=gh-aw]")).toBeNull();
    expect(text(triage.querySelector("[data-testid=gh-aw]"))).toBe("gh-aw");
    expect([...triage.querySelectorAll("[data-testid=notice]")].map(text)).toEqual([
      "network: the local run has no firewall",
    ]);
    const title = triage.querySelector<HTMLButtonElement>("[data-testid=title]")!;
    expect(title.disabled).toBe(true);
    expect(review.querySelector<HTMLButtonElement>("[data-testid=title]")!.disabled).toBe(false);
    expect(triage.querySelector("[data-testid=run]")!.getAttribute("data-reason")).toBe(
      "runs only on an issue or pull request",
    );
  });

  it.each([
    ["app", true, null],
    ["app", false, "not compiled: run `gh aw compile` and push"],
    ["box::far", true, "local spaces only"],
  ])("offers Run on GitHub and the trial in %s, compiled %s", async (focus, compiled, reason) => {
    machineList = [box()];
    const { el } = await render(
      listOf({ project: [row("review"), row("triage", { ghAw: true, compiled })] }),
      focus,
    );
    const [review, triage] = rows(el);
    expect(review.querySelector("[data-testid=run-github]")).toBeNull();
    const run = triage.querySelector<HTMLButtonElement>("[data-testid=run-github]")!;
    expect(run.getAttribute("data-reason")).toBe(reason);
    expect(run.disabled).toBe(reason !== null);
    const trial = triage.querySelector<HTMLButtonElement>("[data-testid=try-github]")!;
    expect(trial.disabled).toBe(focus !== "app");
  });

  it("tags an untrusted and a changed project script, not a trusted or a user script", async () => {
    const { el } = await render(
      listOf({
        project: [
          row("a", { trust: "untrusted" }),
          row("b", { trust: "changed" }),
          row("c", { trust: "trusted" }),
        ],
        user: [row("d")],
      }),
    );
    const tags = rows(el).map((r) => text(r.querySelector("[data-testid=trust]")));
    expect(tags).toEqual(["Not trusted", "Changed", "", ""]);
  });

  it("tags a trusted script whose schedule needs consent and opens the dialog for it (#1357)", async () => {
    const { el, show } = await render(
      listOf({
        project: [
          row("timed", {
            trust: "trusted",
            needsScheduleConsent: true,
            triggers: ["schedule x"],
          }),
          row("plain", { trust: "trusted" }),
        ],
      }),
    );
    const [timed, plain] = rows(el);
    expect(text(timed.querySelector("[data-testid=schedule-consent]"))).toBe(
      "Schedule needs consent",
    );
    expect(plain.querySelector("[data-testid=schedule-consent]")).toBeNull();
    expect(plain.querySelector("[data-testid=review-schedule]")).toBeNull();
    tauri.answer("scripts_trust_ask", () => ({}));
    timed.querySelector<HTMLButtonElement>("[data-testid=review-schedule]")!.click();
    await show();
    expect(tauri.calls("scripts_trust_ask")).toEqual([{ dir: "/work/app", file: "timed.md" }]);
    expect(tauri.calls("scripts_run")).toEqual([]);
  });

  describe("schedules (#1358)", () => {
    const timed = (more: Partial<ScriptRow> = {}) =>
      row("timed", {
        trust: "trusted",
        triggers: ["schedule 0 9 * * * (UTC)"],
        droppedTools: ["Bash", "WebFetch"],
        ...more,
      });
    const entry = (more: Record<string, unknown> = {}) => ({
      key: "script|/work/app|.agents/scripts/timed.md|0 9 * * *|UTC",
      kind: "script",
      cron: "0 9 * * *",
      timezone: "UTC",
      dir: "/work/app",
      mode: ".agents/scripts/timed.md",
      root: "/work/app",
      path: ".agents/scripts/timed.md",
      enabled: true,
      next_ms: new Date(2026, 0, 11, 9, 0).getTime(),
      last: { outcome: "skipped", at_ms: new Date(2026, 0, 10, 9, 0).getTime(), reason: "paused" },
      ...more,
    });
    const one = (more?: Record<string, unknown>) => {
      tauri.answer("schedules_list", () => ({ paused: false, schedules: [entry(more)] }));
    };
    const sched = async (r: ScriptRow = timed()) => {
      const out = await render(listOf({ project: [r] }));
      return { ...out, item: rows(out.el)[0] };
    };

    it("shows the next run, the last result, the switch and the dropped tools", async () => {
      one();
      const { item } = await sched();
      expect(text(item.querySelector("[data-testid=schedule-next]"))).toBe(
        "Next: 2026-01-11 09:00",
      );
      expect(text(item.querySelector("[data-testid=schedule-last]"))).toBe("skipped");
      expect(item.querySelector("[data-testid=schedule-reason]")).toBeNull();
      expect(item.querySelector<HTMLInputElement>("[data-testid=schedule-switch]")!.checked).toBe(
        true,
      );
      expect(text(item.querySelector("[data-testid=schedule-dropped]"))).toBe(
        "A triggered run drops: Bash, WebFetch",
      );
    });

    it("writes triggers.disabledScripts and not the script when the switch goes off", async () => {
      one();
      const { item, show } = await sched();
      const box = item.querySelector<HTMLInputElement>("[data-testid=schedule-switch]")!;
      box.checked = false;
      box.dispatchEvent(new Event("change"));
      await show();
      expect(tauri.calls("set_script_schedule_enabled")).toEqual([
        { root: "/work/app", path: ".agents/scripts/timed.md", enabled: false },
      ]);
      expect(tauri.calls("scripts_write")).toEqual([]);
    });

    it("puts a failed switch back and says why in a toast", async () => {
      one();
      const { item, show } = await sched();
      tauri.answer("set_script_schedule_enabled", () => {
        throw new Error("disk full");
      });
      const fail = vi.spyOn(TestBed.inject(SpaceActions), "fail");
      const box = item.querySelector<HTMLInputElement>("[data-testid=schedule-switch]")!;
      box.checked = false;
      box.dispatchEvent(new Event("change"));
      await vi.waitFor(() => expect(fail).toHaveBeenCalled());
      await show();
      expect(box.checked).toBe(true);
      expect(fail).toHaveBeenCalledOnce();
      expect(fail.mock.calls[0][0]).toContain("disk full");
    });

    it("says why a script is not scheduled", async () => {
      one({ reason: "the runner refuses a triggered run with the harness copilot", next_ms: null });
      const server = await sched();
      expect(text(server.item.querySelector("[data-testid=schedule-reason]"))).toBe(
        "Not scheduled: the runner refuses a triggered run with the harness copilot",
      );
      expect(text(server.item.querySelector("[data-testid=schedule-next]"))).toBe(
        "Next: Not scheduled",
      );
      const waiting = await sched(timed({ trust: "changed" }));
      expect(text(waiting.item.querySelector("[data-testid=schedule-reason]"))).toBe(
        "Not scheduled: waiting for trust",
      );
      const consent = await sched(timed({ needsScheduleConsent: true }));
      expect(text(consent.item.querySelector("[data-testid=schedule-reason]"))).toBe(
        "Not scheduled: needs consent",
      );
    });

    it("says why the GitHub trigger of a machine's script does not run (#1842)", async () => {
      one();
      const why = "GitHub triggers do not run for a script on another machine";
      const github = "github when a workflow run of o/r fails";
      const only = await sched(timed({ triggers: [github], githubReason: why }));
      expect(text(only.item.querySelector("[data-testid=schedule-reason]"))).toBe(
        `Not scheduled: ${why}`,
      );
      expect(only.item.querySelector("[data-testid=schedule-switch]")).toBeNull();
      const triggers = ["schedule 0 9 * * * (UTC)", github];
      const both = await sched(timed({ triggers, githubReason: why }));
      expect(text(both.item.querySelector("[data-testid=schedule-github]"))).toBe(why);
      expect(text(both.item.querySelector("[data-testid=schedule-next]"))).toBe(
        "Next: 2026-01-11 09:00",
      );
    });

    it("gives a user script no switch and the reason", async () => {
      one();
      const { el } = await render(listOf({ user: [timed({ trust: null })] }));
      const item = rows(el)[0];
      expect(item.querySelector("[data-testid=schedule-switch]")).toBeNull();
      expect(text(item.querySelector("[data-testid=schedule-reason]"))).toContain("user script");
    });

    it("shows the schedule of a machine's script that the local server holds for it (#1599)", async () => {
      machineList = [box()];
      // The same root and path on this machine is another script.
      const remote = entry({
        key: "box|script|/srv/app|.agents/scripts/timed.md|0 9 * * *|UTC",
        dir: "/srv/app",
        root: "/srv/app",
        machine: "box",
        last: { outcome: "ok", at_ms: new Date(2026, 0, 10, 9, 0).getTime() },
      });
      const local = entry({ root: "/srv/app", dir: "/srv/app", enabled: false });
      tauri.answer("schedules_list", () => ({ paused: false, schedules: [local, remote] }));
      const list = listOf({
        projectDir: "/srv/app/.agents/scripts",
        userDir: null,
        project: [timed({ droppedTools: [] })],
      });
      const { el, show } = await render(list, "box::far");
      const item = rows(el)[0]!;
      expect(text(item.querySelector("[data-testid=schedule-next]"))).toBe(
        "Next: 2026-01-11 09:00",
      );
      expect(text(item.querySelector("[data-testid=schedule-last]"))).toBe("ok");
      const sw = item.querySelector<HTMLInputElement>("[data-testid=schedule-switch]")!;
      expect(sw.checked).toBe(true);
      sw.checked = false;
      sw.dispatchEvent(new Event("change"));
      await show();
      expect(tauri.calls("set_script_schedule_enabled")).toEqual([
        { root: "box::/srv/app", path: ".agents/scripts/timed.md", enabled: false },
      ]);
    });

    it("offers the schedule consent of a machine's script and asks the machine (#1599)", async () => {
      machineList = [box()];
      tauri.answer("schedules_list", () => ({ paused: false, schedules: [] }));
      tauri.answer("scripts_remote_trust_ask", () => ({
        name: "timed",
        path: "/srv/app/.agents/scripts/timed.md",
        text: "x",
        hash: "h",
        changed: false,
        trusted: true,
        schedule: null,
      }));
      const list = listOf({
        projectDir: "/srv/app/.agents/scripts",
        userDir: null,
        project: [timed({ needsScheduleConsent: true })],
      });
      const { el, show } = await render(list, "box::far");
      const item = rows(el)[0]!;
      expect(text(item.querySelector("[data-testid=schedule-reason]"))).toBe(
        "Not scheduled: needs consent",
      );
      item.querySelector<HTMLButtonElement>("[data-testid=review-schedule]")!.click();
      await show();
      expect(tauri.calls("scripts_remote_trust_ask")).toEqual([
        { spaceId: "box::far", dir: "/work/box::far", file: "timed.md" },
      ]);
      expect(tauri.calls("scripts_trust_ask")).toEqual([]);
    });

    it("shows nothing for a script without triggers", async () => {
      one();
      const { item } = await sched(row("plain", { trust: "trusted" }));
      expect(item.querySelector("[data-testid=schedule]")).toBeNull();
    });
  });

  it("brings the registrations in line when a file of its directory changes (#1357)", async () => {
    const { show } = await render();
    tauri.emit("scripts", { dir: "/work/app" });
    await show();
    expect(tauri.calls("scripts_schedules_reconcile")).toEqual([{ dirs: ["/work/app"] }]);
  });

  describe("a space of a machine (#1097)", () => {
    const remoteList = (more: Partial<ScriptList> = {}) =>
      listOf({ projectDir: "/srv/app/.agents/scripts", userDir: null, ...more });

    it("lists the machine's project scripts read-only with their trust, no user scripts", async () => {
      machineList = [box()];
      const { el } = await render(
        remoteList({ project: [row("r", { trust: "untrusted" }), row("s", { trust: "trusted" })] }),
        "box::far",
      );
      expect(tauri.calls("scripts_remote_list")).toEqual([
        { machine: "box", dir: "/work/box::far" },
      ]);
      expect(tauri.calls("scripts_list")).toEqual([]);
      expect(tauri.calls("scripts_watch")).toEqual([]);
      const [r, s] = rows(group(el, "project"));
      expect(text(r.querySelector("[data-testid=trust]"))).toBe("Not trusted");
      expect(s.querySelector("[data-testid=trust]")).toBeNull();
      expect(r.querySelector<HTMLButtonElement>("[data-testid=title]")!.disabled).toBe(true);
      expect(text(el.querySelector("[data-testid=user-remote]"))).toContain("box");
      expect(el.querySelector("[data-testid=remote]")).toBeNull();
    });

    it("reads again on scripts.changed of its machine and root only", async () => {
      machineList = [box()];
      const { show } = await render(remoteList(), "box::far");
      tauri.invoke.mockClear();
      tauri.emit("machine:event", {
        machine: "lab",
        kind: "scripts.changed",
        data: { root: "/srv/app" },
      });
      tauri.emit("machine:event", {
        machine: "box",
        kind: "scripts.changed",
        data: { root: "/srv/x" },
      });
      await show();
      expect(tauri.calls("scripts_remote_list")).toEqual([]);
      tauri.emit("machine:event", {
        machine: "box",
        kind: "scripts.changed",
        data: { root: "/srv/app" },
      });
      await show();
      expect(tauri.calls("scripts_remote_list")).toHaveLength(1);
    });

    it("says why a machine that is not connected is not read", async () => {
      machineList = [box({ state: "offline", error: "timed out" } as Partial<MachineStatus>)];
      const { el } = await render(remoteList(), "box::far");
      expect(text(el.querySelector("[data-testid=remote-blocked]"))).toBe(
        "The scripts of box cannot be read: box is offline: timed out",
      );
      expect(tauri.calls("scripts_remote_list")).toEqual([]);
      expect(el.querySelector("[data-testid=scripts-loading]")).toBeNull();
    });

    it("offers the update of a server too old for scripts", async () => {
      machineList = [
        box({
          state: "incompatible",
          serverVersion: "0.49.0",
          serverProtocol: 13,
          appVersion: "0.51.0",
          appProtocol: 14,
        } as Partial<MachineStatus>),
      ];
      tauri.answer("machine_install_plan", () => null);
      const { el, show, editor } = await render(remoteList(), "box::far");
      expect(text(el.querySelector("[data-testid=outdated]"))).toContain(
        "The poimen-server on box is too old for agent scripts.",
      );
      el.querySelector<HTMLButtonElement>("[data-testid=update-server]")!.click();
      await show();
      expect(editor.activeId()).toContain("settings");
      expect(tauri.calls("machine_install_plan")).toEqual([{ name: "box" }]);
    });

    it("runs a script there and refuses one that needs a selection", async () => {
      machineList = [box()];
      tauri.answer("scripts_remote_run", () => ({
        status: "started",
        terminalId: "box::t9",
        name: "a",
      }));
      const { el, show } = await render(
        remoteList({ project: [row("a"), row("s", { usesSelection: true })] }),
        "box::far",
      );
      const run = (r: Element) => r.querySelector<HTMLButtonElement>("[data-testid=run]")!;
      const [a, sel] = rows(group(el, "project"));
      expect(run(sel).disabled).toBe(true);
      expect(run(sel).dataset["reason"]).toBe("a selection cannot be passed to a remote run yet");
      run(a).click();
      await show();
      expect(tauri.calls("scripts_remote_run")).toEqual([
        {
          spaceId: "box::far",
          dir: "/work/box::far",
          file: "a.md",
          place: "project",
          inputs: {},
          activeFile: null,
          trustedHash: null,
          schedule: false,
        },
      ]);
      expect(tauri.calls("scripts_run")).toEqual([]);
    });

    it("pins under the machine and its root", async () => {
      machineList = [box()];
      const { el, show } = await render(remoteList({ project: [row("a")] }), "box::far");
      el.querySelector<HTMLButtonElement>("[data-testid=pin]")!.click();
      await show();
      expect(tauri.calls("set_pinned_scripts")).toEqual([{ pinned: { "box::/srv/app": ["a"] } }]);
    });
  });

  it("names the directory in the empty state of a space without scripts", async () => {
    const { el } = await render(listOf({ projectDirExists: false }));
    expect(text(el.querySelector("[data-testid=project-empty]"))).toContain(
      "/work/app/.agents/scripts",
    );
    expect(text(el.querySelector("[data-testid=user-empty]"))).toContain(
      "/home/u/.config/agent-scripts/scripts",
    );
  });

  it("names the directory in the empty state without a space", async () => {
    const { el } = await render(listOf({ projectDir: null, projectDirExists: false }), null);
    expect(text(el.querySelector("[data-testid=no-space]"))).toContain(".agents/scripts/");
    expect(tauri.calls("scripts_list")).toEqual([{ dir: null }]);
  });

  it("shows a directory error and a failed call", async () => {
    const { el } = await render(listOf({ errors: ["/x: denied"] }));
    expect(text(el.querySelector("[data-testid=directory-error]"))).toContain("/x: denied");
    tauri.reset();
    const failed = await render(listOf());
    tauri.answer("scripts_list", () => {
      throw new Error("boom");
    });
    tauri.emit("scripts", { dir: "/work/app" });
    await failed.show();
    expect(text(failed.el.querySelector("[data-testid=error]"))).toContain("boom");
  });

  it("reads again on a change of its directory only", async () => {
    const { el, show } = await render();
    tauri.answer("scripts_list", () => listOf({ project: [row("new")] }));
    tauri.emit("scripts", { dir: "/work/other" });
    await show();
    expect(rows(el)).toHaveLength(0);
    tauri.emit("scripts", { dir: "/work/app" });
    await show();
    expect(rows(el)).toHaveLength(1);
  });

  it("follows the focused space and moves its watch", async () => {
    const { editor, show, fixture } = await render();
    expect(tauri.calls("scripts_watch").at(-1)).toEqual({ dir: "/work/app" });
    // Only what the focus change causes (the fixture of an earlier test unwatches late).
    tauri.invoke.mockClear();
    editor.activate(spaceTab("app"));
    editor.openSpace("other");
    await show();
    expect(tauri.calls("scripts_unwatch")).toEqual([{ dir: "/work/app" }]);
    expect(tauri.calls("scripts_watch")).toEqual([{ dir: "/work/other" }]);
    fixture.destroy();
    expect(tauri.calls("scripts_unwatch").at(-1)).toEqual({ dir: "/work/other" });
  });

  describe("Run (#1094)", () => {
    const run = (el: Element) => el.querySelector<HTMLButtonElement>("[data-testid=run]")!;

    it("has a Run button per valid script that starts it in the focused space", async () => {
      tauri.answer("scripts_run", () => ({ status: "started", terminalId: "app:t9", name: "a" }));
      const { el, show } = await render(
        listOf({
          project: [row("a", { fileName: "a.md" }), row("bad", { errors: ["body: empty"] })],
          user: [row("u")],
        }),
      );
      const [a, bad] = rows(group(el, "project"));
      expect(bad.querySelector("[data-testid=run]")).toBeNull();
      expect(run(a).disabled).toBe(false);
      run(a).click();
      await show();
      expect(tauri.calls("scripts_run")).toEqual([
        {
          spaceId: "app",
          dir: "/work/app",
          place: "project",
          file: "a.md",
          inputs: {},
          activeFile: null,
          selection: null,
          trustedHash: null,
          schedule: false,
        },
      ]);
      run(rows(group(el, "user"))[0]).click();
      await show();
      expect(tauri.calls("scripts_run").at(-1)).toMatchObject({ place: "user", file: "u.md" });
    });

    it("disables Run with the reason while the script needs a file or a selection", async () => {
      const { el, show } = await render(
        listOf({ user: [row("f", { usesFile: true }), row("s", { usesSelection: true })] }),
      );
      const [f, s] = rows(group(el, "user"));
      expect(run(f).disabled).toBe(true);
      expect(run(s).disabled).toBe(true);
      expect(run(f).dataset["reason"]).toBe("needs an open file");
      expect(run(s).dataset["reason"]).toBe("needs a selection");
      run(f).click();
      await show();
      expect(tauri.calls("scripts_run")).toEqual([]);
    });

    it("runs nothing in a space of a machine that is not connected", async () => {
      machineList = [box({ state: "connecting" } as Partial<MachineStatus>)];
      const { el } = await render(listOf(), "box::far");
      expect(rows(el)).toHaveLength(0);
      expect(tauri.calls("scripts_run")).toEqual([]);
      expect(tauri.calls("scripts_remote_run")).toEqual([]);
    });
  });

  describe("pinning to the toolbar (#1317)", () => {
    const button = (el: Element, id: "pin" | "unpin") =>
      el.querySelector<HTMLButtonElement>(`[data-testid=${id}]`);

    it("pins a script per repository root, in the order of the pins, and unpins it", async () => {
      const { el, show } = await render(listOf({ project: [row("a"), row("b")] }));
      const [a, b] = rows(group(el, "project"));
      expect(text(button(a, "pin"))).toBe("Pin to toolbar");
      button(b, "pin")!.click();
      await show();
      button(a, "pin")!.click();
      await show();
      expect(tauri.calls("set_pinned_scripts")).toEqual([
        { pinned: { "/work/app": ["b"] } },
        { pinned: { "/work/app": ["b", "a"] } },
      ]);
      expect(button(a, "pin")).toBeNull();
      button(b, "unpin")!.click();
      await show();
      expect(tauri.calls("set_pinned_scripts").at(-1)).toEqual({
        pinned: { "/work/app": ["a"] },
      });
    });

    it("offers no pin for an invalid script and drops the root when its last pin goes", async () => {
      const { el, show } = await render(
        listOf({ project: [row("a"), row("bad", { errors: ["body: empty"] })] }),
      );
      const [a, bad] = rows(group(el, "project"));
      expect(button(bad, "pin")).toBeNull();
      button(a, "pin")!.click();
      await show();
      button(a, "unpin")!.click();
      await show();
      expect(tauri.calls("set_pinned_scripts").at(-1)).toEqual({ pinned: {} });
    });

    it("lists a pinned script that is gone once as pinned, missing, with Unpin", async () => {
      const { el, show } = await render(listOf({ project: [row("a")] }));
      await TestBed.inject(SettingsStore).write(
        { pinnedScripts: { "/work/app": ["a", "gone"] } },
        "pins",
        "set_pinned_scripts",
        {},
      );
      await show();
      const missing = [...el.querySelectorAll("[data-testid=missing]")];
      expect(missing.map((m) => text(m.querySelector("[data-testid=missing-name]")))).toEqual([
        "gone",
      ]);
      expect(text(missing[0])).toContain("pinned, missing");
      button(missing[0], "unpin")!.click();
      await show();
      expect(el.querySelector("[data-testid=missing]")).toBeNull();
      expect(tauri.calls("set_pinned_scripts").at(-1)).toEqual({
        pinned: { "/work/app": ["a"] },
      });
    });

    it("keeps the pins of another repository out of the list", async () => {
      const { el, show } = await render(listOf({ project: [row("a")] }));
      await TestBed.inject(SettingsStore).write(
        { pinnedScripts: { "/other": ["x"] } },
        "pins",
        "set_pinned_scripts",
        {},
      );
      await show();
      expect(el.querySelector("[data-testid=missing]")).toBeNull();
    });
  });
});
