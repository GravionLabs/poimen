// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { GhAwCloud } from "../core/gh-aw-cloud";
import { SettingsStore } from "../core/settings";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { CloudRuns, cloudCost, cloudDirs, type CloudRunsResult } from "./cloud-runs";
import { provideCloudRuns } from "./cloud-runs-start";
import { DeliverView } from "./deliver-view";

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

afterEach(() => vi.useRealTimers());

/** An ISO time `hours` before now: the runs of the fixtures stay inside the 7-day period. */
const hoursAgo = (hours: number) => new Date(Date.now() - hours * 60 * 60 * 1000).toISOString();

const ANSWER: CloudRunsResult = {
  extensionMissing: true,
  repos: [
    {
      key: "github.com/o/r",
      name: "o/r",
      root: "/src/r",
      error: null,
      runs: [
        {
          id: 3,
          attempt: 1,
          workflow: "triage",
          engine: "claude",
          event: "issue_comment",
          actor: "octocat",
          state: "success",
          startedAt: hoursAgo(2),
          durationSecs: 65,
          url: "https://github.com/o/r/actions/runs/3",
          detail: {
            tokens: 182344,
            aiCredits: 4.25,
            created: [{ kind: "create_issue", url: "https://github.com/o/r/issues/7", number: 7 }],
            staged: false,
            preview: null,
          },
        },
        {
          id: 2,
          attempt: 1,
          workflow: "report",
          engine: null,
          event: "schedule",
          actor: "octocat",
          state: "success",
          startedAt: hoursAgo(48),
          durationSecs: 3,
          url: "https://github.com/o/r/actions/runs/2",
          detail: {
            tokens: null,
            aiCredits: null,
            created: [],
            staged: true,
            preview: "create issue: Flaky test",
          },
        },
      ],
    },
  ],
};

interface SpaceFixture {
  cwd?: string;
}

function setup(spaces: SpaceFixture[], pollSeconds = 60, configure = () => {}) {
  tauri.reset();
  tauri.answer("get_settings", () => ({ cloudPollSeconds: pollSeconds }));
  tauri.answer("github_aw_runs", () => ANSWER);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
  configure();
  const store = TestBed.inject(SpacesStore);
  vi.spyOn(store, "snapshot").mockReturnValue({
    spaces: spaces.map((s, i) => ({
      space_id: `w${i}`,
      label: "s",
      number: i,
      agent_status: "idle",
      ...s,
    })),
    tabs: [],
    terminals: [],
  });
}

describe("cloudDirs", () => {
  it("names each directory once, with the repositories of a multi-repo task", () => {
    const space = { space_id: "w", label: "s", number: 1, agent_status: "idle" as const };
    expect(
      cloudDirs([
        { ...space, cwd: "/a", repos: [{ path: "/b" } as never] },
        { ...space, cwd: "/a" },
        space,
      ]),
    ).toEqual(["/a", "/b"]);
  });
});

describe("cloudCost", () => {
  it("says only what gh-aw reports", () => {
    const detail = { created: [], staged: false, preview: null };
    expect(cloudCost({ ...detail, tokens: 182344, aiCredits: 4.25 })).toBe(
      "182k tokens · 4.25 AI credits",
    );
    expect(cloudCost({ ...detail, tokens: null, aiCredits: null })).toBe("");
  });
});

describe("CloudRuns", () => {
  it("starts with the app, without a reader of the runs", async () => {
    setup([{ cwd: "/src/r" }], 60, () =>
      TestBed.configureTestingModule({ providers: [provideCloudRuns()] }),
    );
    await vi.waitFor(() => {
      TestBed.tick();
      expect(tauri.calls("github_aw_runs").length).toBeGreaterThan(0);
    });
  });

  it("does not ask without a space", async () => {
    setup([]);
    vi.useFakeTimers();
    const cloud = TestBed.inject(CloudRuns);
    TestBed.tick();
    await vi.advanceTimersByTimeAsync(180_000);
    expect(cloud.repos()).toEqual([]);
    expect(tauri.calls("github_aw_runs")).toEqual([]);
  });

  it("reads the repositories of the spaces at the interval of the setting", async () => {
    setup([{ cwd: "/src/r" }], 45);
    await TestBed.inject(SettingsStore).start();
    vi.useFakeTimers();
    const cloud = TestBed.inject(CloudRuns);
    TestBed.tick();
    await vi.advanceTimersByTimeAsync(0);
    expect(tauri.calls("github_aw_runs")).toEqual([{ dirs: ["/src/r"] }]);
    expect(cloud.extensionMissing()).toBe(true);

    await vi.advanceTimersByTimeAsync(44_000);
    expect(tauri.calls("github_aw_runs")).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(tauri.calls("github_aw_runs")).toHaveLength(2);
  });

  it("keeps the runs of a repository whose read failed", async () => {
    setup([{ cwd: "/src/r" }]);
    const cloud = TestBed.inject(CloudRuns);
    await cloud.poll();
    tauri.answer("github_aw_runs", () => ({
      extensionMissing: false,
      repos: [{ ...ANSWER.repos[0]!, runs: [], error: { kind: "offline" } }],
    }));
    await cloud.poll();
    expect(cloud.repos()[0]!.runs).toHaveLength(2);
    expect(cloud.repos()[0]!.error).toEqual({ kind: "offline" });
  });
});

describe("cloud runs in the Runs view", () => {
  async function render(deliverEnabled: boolean, answer: CloudRunsResult = ANSWER) {
    setup([{ cwd: "/src/r" }], 60, () =>
      TestBed.overrideComponent(DeliverView, {
        set: {
          templateUrl: undefined,
          styleUrl: undefined,
          template: readFileSync("src/app/deliver/deliver-view.html", "utf8"),
        },
      }),
    );
    tauri.answer("get_settings", () => ({ deliverEnabled }));
    tauri.answer("github_aw_runs", () => answer);
    await TestBed.inject(SettingsStore).start();
    await TestBed.inject(CloudRuns).poll();
    const fixture = TestBed.createComponent(DeliverView);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  const text = (el: Element | null | undefined) => el?.textContent?.replace(/\s+/g, " ").trim();

  it("offers to cancel a run that is not finished, after a confirmation", async () => {
    const [done] = ANSWER.repos[0]!.runs;
    const running = { ...done!, id: 9, state: "running" as const, detail: null };
    const repo = { ...ANSWER.repos[0]!, runs: [running, done!] };
    const el = await render(false, { extensionMissing: false, repos: [repo] });
    const [first, second] = [...el.querySelectorAll("[data-testid=cloud-run]")];
    expect(second?.querySelector("[data-testid=cloud-cancel]")).toBeNull();
    first?.querySelector<HTMLButtonElement>("[data-testid=cloud-cancel]")?.click();
    const actions = TestBed.inject(GhAwCloud);
    expect(tauri.calls("gh_aw_cloud_cancel")).toEqual([]);
    await actions.confirm();
    expect(tauri.calls("gh_aw_cloud_cancel")).toEqual([{ dir: "/src/r", runId: 9 }]);
  });

  it("sums the runs per workflow over the chosen period, 7 days by default", async () => {
    const [triage, report] = ANSWER.repos[0]!.runs;
    const old = { ...triage!, id: 8, startedAt: hoursAgo(200) };
    const el = await render(false, {
      extensionMissing: false,
      repos: [{ ...ANSWER.repos[0]!, runs: [triage!, report!, old] }],
    });
    // The name and the sums are two elements: each total is its name, then its sums.
    const totals = () =>
      [...el.querySelectorAll("[data-testid=cloud-total]")].map((t) => [
        text(t?.querySelector("strong")),
        text(t?.querySelector(".hint")),
      ]);
    const pressed = () =>
      el.querySelector("[data-testid=cloud-period] [aria-pressed=true]")?.textContent?.trim();
    expect(pressed()).toBe("7 days");
    expect(totals()).toEqual([
      ["report", "1 run · 1 without cost data"],
      ["triage", "1 run · 182k tokens · 4.25 AI credits"],
    ]);
    expect(el.querySelectorAll("[data-testid=cloud-run]")).toHaveLength(2);

    el.querySelector<HTMLButtonElement>("[data-period=day]")?.click();
    TestBed.tick();
    expect(pressed()).toBe("24 h");
    expect(totals()).toEqual([["triage", "1 run · 182k tokens · 4.25 AI credits"]]);
    expect(el.querySelectorAll("[data-testid=cloud-run]")).toHaveLength(1);
    expect(el.querySelector("[data-testid=cloud-empty]")).toBeNull();
  });

  it("lists them as cloud runs with cost, safe outputs and the preview of a staged run", async () => {
    const el = await render(false);
    const [first, staged] = [...el.querySelectorAll("[data-testid=cloud-run]")];
    expect(text(first?.querySelector("[data-testid=cloud-meta]"))).toContain(
      "issue_comment · octocat · claude",
    );
    expect(text(first)).toContain("cloud");
    expect(text(first?.querySelector("[data-testid=cloud-meta]"))).toContain("1 min 05 s");
    expect(text(first?.querySelector("[data-testid=cloud-cost]"))).toBe(
      "182k tokens · 4.25 AI credits",
    );
    expect(text(first?.querySelector("[data-testid=cloud-output]"))).toBe("create issue #7");
    expect(staged?.querySelector("[data-testid=cloud-output]")).toBeNull();
    expect(text(staged?.querySelector("[data-testid=cloud-preview]"))).toBe(
      "create issue: Flaky test",
    );
    expect(el.querySelectorAll("[data-testid=cloud-extension]")).toHaveLength(1);
    expect(el.querySelector("[data-testid=empty]")).toBeNull();
  });
});
