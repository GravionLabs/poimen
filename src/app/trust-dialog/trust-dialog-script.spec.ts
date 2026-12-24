// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ScriptRuns } from "../core/script-runs";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { TrustDialog } from "./trust-dialog";

const bridge = { invoke: vi.fn(), listen: vi.fn(async () => () => undefined) };
const store = { refresh: vi.fn(async () => undefined), snapshot: () => ({}) };

const TEXT = "---\ndescription: Reviews\n---\nReview the diff of {dir}.\n";
const ask = (more = {}) => ({
  status: "ask",
  name: "review",
  path: "/work/app/.agents/scripts/review.md",
  text: TEXT,
  hash: "h1",
  changed: false,
  ...more,
});
const row = {
  path: "/work/app/.agents/scripts/review.md",
  fileName: "review.md",
  name: "review",
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: "untrusted",
  inputs: [],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  droppedTools: [],
} as const;

async function setup(
  answer: (args: Record<string, unknown>) => unknown,
  open: (runs: ScriptRuns) => unknown = (runs) => runs.start(row, "project", "s1", "/work/app"),
) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpacesStore, useValue: store },
    ],
  });
  TestBed.overrideComponent(TrustDialog, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/trust-dialog/trust-dialog.html", "utf8"),
    },
  });
  bridge.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) =>
    command === "scripts_run" || command === "scripts_trust_ask" || command === "scripts_trust"
      ? answer({ ...args, command })
      : undefined,
  );
  const runs = TestBed.inject(ScriptRuns);
  const fixture = TestBed.createComponent(TrustDialog);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  void open(runs);
  await vi.waitFor(() => expect(runs.trust()).not.toBeNull());
  await settle();
  const click = async (selector: string) => {
    root.querySelector<HTMLButtonElement>(selector)!.click();
    await settle();
  };
  const runCalls = () => bridge.invoke.mock.calls.filter(([c]) => c === "scripts_run");
  const trustCalls = () => bridge.invoke.mock.calls.filter(([c]) => c === "scripts_trust");
  return { runs, root, click, runCalls, trustCalls, settle };
}

describe("TrustDialog for a script (#1094)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(() => bridge.invoke.mockReset());

  it("shows the frontmatter and the prompt of the read and runs nothing before the answer", async () => {
    const { root, runCalls } = await setup(() => ask());
    expect(root.querySelector("[data-testid=script-text]")?.textContent).toBe(TEXT);
    expect(root.textContent).toContain("/work/app/.agents/scripts/review.md");
    expect(root.querySelector("[data-testid=script-hint]")?.textContent).toContain(
      "not been trusted",
    );
    expect(runCalls()).toHaveLength(1);
  });

  it("shows hidden characters of the prompt as escapes, with a warning", async () => {
    const { root } = await setup(() => ask({ text: "Review.\u200b\n\u202eevil\n" }));
    expect(root.querySelector("[data-testid=script-text]")?.textContent).toBe(
      "Review.\\u{200B}\n\\u{202E}evil\n",
    );
    expect(root.querySelector("[data-testid=hidden-characters]")).not.toBeNull();
  });

  it("says that a script changed since it was trusted", async () => {
    const { root } = await setup(() => ask({ changed: true }));
    expect(root.querySelector("[data-testid=script-hint]")?.textContent).toContain("changed");
  });

  it("Trust and run runs it with the hash it showed", async () => {
    const { root, click, runCalls } = await setup((args) =>
      args["trustedHash"] ? { status: "started", terminalId: "s1:t2", name: "review" } : ask(),
    );
    await click(".confirm");
    expect(runCalls().map(([, args]) => args.trustedHash)).toEqual([null, "h1"]);
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("Cancel starts nothing and closes the dialog", async () => {
    const { root, click, runCalls } = await setup(() => ask());
    await click(".cancel");
    expect(runCalls()).toHaveLength(1);
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("asks again when the file changed after the dialog", async () => {
    const { root, click, runCalls } = await setup(() => ask());
    bridge.invoke.mockImplementation(async () => ask({ hash: "h2", changed: true }));
    await click(".confirm");
    expect(runCalls()).toHaveLength(2);
    expect(root.querySelector("dialog")).not.toBeNull();
    expect(root.querySelector("[data-testid=script-hint]")?.textContent).toContain("changed");
  });

  it("Cancel has the focus, Enter does not trust, Escape cancels and the focus goes back", async () => {
    const opener = focusOpener();
    const { root, runCalls, runs, settle } = await setup(() => ask());
    expectFocusInside(root);
    expect(document.activeElement?.textContent).toContain("Cancel");
    press("Enter");
    expect(runCalls()).toHaveLength(1);
    press("Escape");
    await vi.waitFor(() => expect(runs.trust()).toBeNull());
    await settle();
    expect(document.activeElement).toBe(opener);
  });
});

const SCHEDULE = {
  triggers: [
    {
      cron: "0 9 * * *",
      timezone: "UTC",
      github: null,
      nextMs: new Date(2026, 0, 2, 9, 0).getTime(),
      error: null,
    },
  ],
  tools: ["Read", "Edit(docs/**)"],
  dropped: ["Bash", "WebFetch"],
  refused: null,
  safeOutputs: false,
};
const timed = (more = {}) => ask({ schedule: SCHEDULE, trusted: false, ...more });

describe("TrustDialog for a script with triggers (#1357)", () => {
  beforeEach(() => bridge.invoke.mockReset());

  it("shows the schedule, the statement and the tools a scheduled run keeps and drops", async () => {
    const { root } = await setup(() => timed());
    const text = (id: string) =>
      root.querySelector(`[data-testid=${id}]`)?.textContent?.trim() ?? "";
    expect(text("trigger")).toContain("0 9 * * * (UTC): next 2026-01-02 09:00");
    expect(text("schedule-statement")).toContain("without a user action");
    expect(text("schedule-statement")).toContain("also while poimen is closed");
    expect(text("schedule-tools")).toBe("Read, Edit(docs/**)");
    expect(text("schedule-dropped")).toBe("Bash, WebFetch");
    expect(root.querySelector(".manual")?.textContent).toContain("Trust for manual runs only");
    expect(root.querySelector(".confirm")?.textContent).toContain("Trust, schedule and run");
  });

  it("names the safe-output tools as the exception of a workflow with safe-outputs", async () => {
    const { root } = await setup(() => timed({ schedule: { ...SCHEDULE, safeOutputs: true } }));
    const text = root.querySelector("[data-testid=schedule-safe-outputs]")?.textContent ?? "";
    expect(text).toContain("nothing is written to GitHub before");
  });

  it("shows no safe-outputs line for a script without safe-outputs", async () => {
    const { root } = await setup(() => timed());
    expect(root.querySelector("[data-testid=schedule-safe-outputs]")).toBeNull();
  });

  it("names each GitHub trigger in words before the consent (#1842)", async () => {
    const none = { cron: "", timezone: "", github: null, nextMs: null, error: null };
    const labeled = "when a label bot is added to an issue of owner/repo";
    const triggers = [
      ...SCHEDULE.triggers,
      { ...none, github: labeled },
      { ...none, github: labeled, error: "GitHub triggers are for bots only" },
      { ...none, error: 'triggers[3]: github must be "owner/repo"' },
    ];
    const { root } = await setup(() => timed({ schedule: { ...SCHEDULE, triggers } }));
    const shown = [...root.querySelectorAll("[data-testid=trigger]")].map((e) => e.textContent);
    expect(shown).toEqual([
      "0 9 * * * (UTC): next 2026-01-02 09:00",
      "when a label bot is added to an issue of owner/repo",
      "when a label bot is added to an issue of owner/repo: GitHub triggers are for bots only",
      'triggers[3]: github must be "owner/repo"',
    ]);
    expect(root.querySelector("[data-testid=schedule-tools]")).not.toBeNull();
  });

  it("Trust for manual runs only runs it without the consent", async () => {
    const { click, runCalls } = await setup((args) =>
      args["trustedHash"] ? { status: "started", terminalId: "s1:t2", name: "review" } : timed(),
    );
    await click(".manual");
    expect(runCalls().map(([, a]) => [a.trustedHash, a.schedule])).toEqual([
      [null, false],
      ["h1", false],
    ]);
  });

  it("the consent goes with the trust of the run", async () => {
    const { click, runCalls } = await setup((args) =>
      args["trustedHash"] ? { status: "started", terminalId: "s1:t2", name: "review" } : timed(),
    );
    await click(".confirm");
    expect(runCalls().at(-1)?.[1]).toMatchObject({
      trustedHash: "h1",
      schedule: true,
    });
  });

  it("Cancel stores nothing", async () => {
    const { root, click, runCalls, trustCalls } = await setup(() => timed());
    await click(".cancel");
    expect(runCalls()).toHaveLength(1);
    expect(trustCalls()).toHaveLength(0);
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("opened from the Scripts tab it asks only the consent and runs nothing", async () => {
    const { root, click, runCalls, trustCalls } = await setup(
      (args) =>
        args["command"] === "scripts_trust" ? { status: "trusted" } : timed({ trusted: true }),
      (runs) => runs.askSchedule(row, "/work/app"),
    );
    expect(root.querySelector("[data-testid=script-hint]")?.textContent).toContain(
      "trusted for manual runs only",
    );
    expect(root.querySelector(".confirm")?.textContent?.trim()).toBe("Trust and schedule");
    await click(".confirm");
    expect(trustCalls().map(([, a]) => a)).toEqual([
      { dir: "/work/app", file: "review.md", hash: "h1", schedule: true },
    ]);
    expect(runCalls()).toHaveLength(0);
    expect(root.querySelector("dialog")).toBeNull();
  });

  it("Cancel has the focus and Enter gives no consent", async () => {
    const { root, trustCalls } = await setup(
      () => timed({ trusted: true }),
      (runs) => runs.askSchedule(row, "/work/app"),
    );
    expectFocusInside(root);
    expect(document.activeElement?.textContent).toContain("Cancel");
    press("Enter");
    expect(trustCalls()).toHaveLength(0);
  });
});
