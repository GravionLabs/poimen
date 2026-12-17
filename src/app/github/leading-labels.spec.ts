// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import {
  DEFAULT_LEADING_LABELS,
  LeadingLabels,
  TONES,
  childLabel,
  labelMark,
  leadingLabel,
  type LeadingLabel,
} from "./leading-labels";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const OWN: LeadingLabel[] = [
  { name: "Goal", tone: "success" },
  { name: "story", tone: "primary" },
];

describe("the default list", () => {
  it("is the list of poimen-core, in its order", () => {
    const rust = JSON.parse(
      readFileSync("src-tauri/crates/poimen-core/src/leading-labels.json", "utf8"),
    ) as LeadingLabel[];
    expect(DEFAULT_LEADING_LABELS).toEqual(rust);
    expect(DEFAULT_LEADING_LABELS.map((l) => l.name)).toEqual([
      "objective",
      "epic",
      "feature",
      "pbi",
      "task",
      "bug",
      "issue",
    ]);
  });

  it("has a badge color for every tone, the same tones as poimen-core", () => {
    const css = readFileSync("src/app/github/github-badges.css", "utf8");
    for (const tone of TONES) {
      expect(css, tone).toMatch(new RegExp(`\\.badge-${tone} \\{\\s*--badge-tone: var\\(`));
    }
    const rust = readFileSync("src-tauri/crates/poimen-core/src/leading_labels.rs", "utf8");
    const listed = /pub const TONES: \[&str; \d+\] = \[([^\]]*)\]/.exec(rust)![1];
    expect(listed.match(/"(\w+)"/g)!.map((t) => t.slice(1, -1))).toEqual([...TONES]);
  });

  it("keeps the tones epic, feature, pbi and bug had before", () => {
    const tone = (name: string) => DEFAULT_LEADING_LABELS.find((l) => l.name === name)?.tone;
    expect(["epic", "feature", "pbi", "bug"].map(tone)).toEqual([
      "accent",
      "warning",
      "primary",
      "danger",
    ]);
  });
});

describe("leadingLabel", () => {
  it("is the first listed label in list order, in any case", () => {
    expect(leadingLabel(["bug", "x", "OBJECTIVE"], DEFAULT_LEADING_LABELS)).toEqual({
      name: "objective",
      tone: "success",
    });
    expect(leadingLabel(["STORY", "goal"], OWN)?.name).toBe("Goal");
  });

  it("is null without a listed label", () => {
    expect(leadingLabel(["docs"], DEFAULT_LEADING_LABELS)).toBeNull();
    expect(leadingLabel([], DEFAULT_LEADING_LABELS)).toBeNull();
    expect(leadingLabel(["epic"], [])).toBeNull();
  });
});

describe("childLabel", () => {
  it("is the entry after the parent's in the list", () => {
    expect(childLabel("objective", DEFAULT_LEADING_LABELS)).toBe("epic");
    expect(childLabel("Epic", DEFAULT_LEADING_LABELS)).toBe("feature");
    expect(childLabel("goal", OWN)).toBe("story");
  });

  it("is none after the last entry, for an unlisted label or without one", () => {
    expect(childLabel("issue", DEFAULT_LEADING_LABELS)).toBeNull();
    expect(childLabel("story", OWN)).toBeNull();
    expect(childLabel("docs", DEFAULT_LEADING_LABELS)).toBeNull();
    expect(childLabel(null, DEFAULT_LEADING_LABELS)).toBeNull();
  });
});

describe("labelMark", () => {
  const mark = (label: string) => labelMark(label, DEFAULT_LEADING_LABELS, []);

  it("has a default icon for the levels and hold labels", () => {
    const names = ["objective", "epic", "feature", "pbi", "task", "bug", "issue"];
    for (const name of [...names, "interactive", "Needs-Decision"]) {
      expect(mark(name).icon, name).not.toBeNull();
    }
    expect(mark("docs")).toEqual({ icon: null, tone: null });
    expect(mark("constructor").icon).toBeNull();
  });

  it("takes the leading entry, then the labelIcons entry, then the default", () => {
    const lead: LeadingLabel[] = [{ name: "epic", tone: "danger", icon: "lock" }];
    const own = [
      { label: "Epic", icon: "bug" },
      { label: "interactive", icon: "lock", tone: "warning" as const },
    ];
    expect(labelMark("EPIC", lead, own)).toEqual({ icon: "lock", tone: "danger" });
    expect(labelMark("interactive", lead, own)).toEqual({ icon: "lock", tone: "warning" });
  });

  it("has no icon for an unknown name, not the default", () => {
    expect(labelMark("bug", [], [{ label: "bug", icon: "rocket" }]).icon).toBeNull();
  });
});

describe("LeadingLabels", () => {
  beforeEach(() => {
    tauri.reset();
    TestBed.resetTestingModule();
  });
  afterEach(() => TestBed.resetTestingModule());

  it("keeps the list of each directory and the defaults for one not read", async () => {
    tauri.answer("github_leading_labels", () => OWN);
    const labels = TestBed.inject(LeadingLabels);
    expect(labels.of("/r")).toBe(DEFAULT_LEADING_LABELS);
    expect(await labels.load("/r")).toEqual(OWN);
    expect(tauri.calls("github_leading_labels")).toEqual([{ dir: "/r" }]);
    expect(labels.of("/r")).toEqual(OWN);
    expect(labels.of("/other")).toBe(DEFAULT_LEADING_LABELS);
  });

  it("marks labels with the icons of the repository", async () => {
    tauri.answer("github_leading_labels", () => OWN);
    tauri.answer("github_label_icons", () => [{ label: "docs", icon: "file" }]);
    const labels = TestBed.inject(LeadingLabels);
    await labels.load("/r");
    await vi.waitFor(() => expect(labels.mark("/r", "docs").icon).toBe("file"));
    expect(labels.mark("/other", "docs").icon).toBeNull();
  });

  it("falls back to the defaults when the command fails", async () => {
    tauri.answer("github_leading_labels", () => {
      throw new Error("boom");
    });
    const labels = TestBed.inject(LeadingLabels);
    expect(await labels.load("/r")).toBe(DEFAULT_LEADING_LABELS);
    expect(labels.of("/r")).toBe(DEFAULT_LEADING_LABELS);
  });
});
