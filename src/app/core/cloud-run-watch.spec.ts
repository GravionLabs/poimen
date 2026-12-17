// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { CloudRuns, type CloudRepo, type CloudRun } from "../deliver/cloud-runs";
import { CloudRunWatch, cloudNews } from "./cloud-run-watch";
import { NotificationCenter } from "./notification-center";
import { Sounds } from "./sounds";

const run = (state: CloudRun["state"], extra: Partial<CloudRun> = {}): CloudRun => ({
  id: 7,
  attempt: 1,
  workflow: "triage",
  engine: null,
  event: "schedule",
  actor: "octocat",
  state,
  startedAt: "2026-12-17T08:00:00Z",
  durationSecs: null,
  url: "https://github.com/o/r/actions/runs/7",
  detail: null,
  ...extra,
});

const repos = (...runs: CloudRun[]): CloudRepo[] => [
  { key: "github.com/o/r", name: "o/r", root: "/src/r", error: null, runs },
];

const detail = (...kinds: string[]) => ({
  tokens: null,
  aiCredits: null,
  staged: false,
  preview: null,
  created: kinds.map((kind) => ({
    kind,
    url: "https://github.com/o/r/pull/9",
    number: 9,
  })),
});

const KEY = "github.com/o/r#7";

describe("cloudNews", () => {
  it("is silent for a run seen first already finished, also when its detail arrives", () => {
    const first = cloudNews(new Set(), new Set(), repos(run("failure")));
    expect(first.news).toEqual([]);
    const later = cloudNews(
      first.next,
      new Set(),
      repos(run("success", { detail: detail("create_pull_request") })),
    );
    expect(later.news).toEqual([]);
  });

  it("reports a failure of a run that was seen running", () => {
    const { next } = cloudNews(new Set(), new Set(), repos(run("running")));
    const { news } = cloudNews(next, new Set(), repos(run("failure")));
    expect(news).toEqual([
      {
        key: KEY,
        failed: true,
        workflow: "triage",
        repository: "o/r",
        url: "https://github.com/o/r/actions/runs/7",
        number: null,
      },
    ]);
  });

  it("waits for the detail of a finished run to report its pull request", () => {
    const finished = cloudNews(new Set([KEY]), new Set(), repos(run("success")));
    expect(finished.news).toEqual([]);
    const { news, next } = cloudNews(
      finished.next,
      new Set(),
      repos(run("success", { detail: detail("create_pull_request") })),
    );
    expect(news).toMatchObject([
      { failed: false, number: 9, url: "https://github.com/o/r/pull/9" },
    ]);
    expect([...next]).toEqual([]);
  });

  it("has nothing to tell of a run that created no pull request", () => {
    const { news, next } = cloudNews(
      new Set([KEY]),
      new Set(),
      repos(run("success", { detail: detail("create_issue") })),
    );
    expect(news).toEqual([]);
    expect([...next]).toEqual([]);
  });

  it("reports a run id once, also after a re-run", () => {
    const { news } = cloudNews(new Set([KEY]), new Set([KEY]), repos(run("failure")));
    expect(news).toEqual([]);
  });

  it("keeps what was seen of a run a failed read left out", () => {
    expect([...cloudNews(new Set([KEY]), new Set(), repos()).next]).toEqual([KEY]);
  });
});

describe("CloudRunWatch", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  const setup = () => {
    const cloud = signal<readonly CloudRepo[]>([]);
    const notifyResult = vi.fn();
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [
        { provide: CloudRuns, useValue: { repos: cloud } },
        { provide: Sounds, useValue: { notifyResult } },
      ],
    });
    TestBed.inject(CloudRunWatch);
    const read = (...runs: CloudRun[]) => {
      cloud.set(repos(...runs));
      TestBed.tick();
    };
    return { read, notifyResult, center: TestBed.inject(NotificationCenter) };
  };

  it("records one entry and plays the blocked sound for a failure", () => {
    const { read, notifyResult, center } = setup();
    read(run("running"));
    read(run("failure"));
    read(run("running"));
    read(run("failure"));
    expect(center.entries()).toMatchObject([
      { status: "error", message: "Cloud run triage failed", label: "o/r" },
    ]);
    expect(notifyResult.mock.calls.map((c) => c[0])).toEqual(["blocked"]);
  });

  it("records the pull request and plays the done sound", () => {
    const { read, notifyResult, center } = setup();
    read(run("running"));
    read(run("success", { detail: detail("create_pull_request") }));
    expect(center.entries()).toMatchObject([
      {
        status: "done",
        message: "Cloud run triage created pull request #9",
        url: "https://github.com/o/r/pull/9",
      },
    ]);
    expect(notifyResult.mock.calls.map((c) => c[0])).toEqual(["done"]);
  });
});
