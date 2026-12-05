import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  SkillStubs,
  actionLabel,
  hasWork,
  installSummary,
  parseAgentStubs,
  type AgentStubs,
} from "./skill-stubs";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const PLAN: AgentStubs[] = [
  {
    agent: "claude",
    dir: "/h/.claude/skills",
    files: [{ path: "/h/.claude/skills/poimen/SKILL.md", action: "write" }],
  },
  {
    agent: "copilot",
    dir: "/h/.copilot/skills",
    files: [
      {
        path: "/h/.copilot/skills/poimen/SKILL.md",
        action: "skip",
        reason: "changed since poimen wrote it; kept",
      },
    ],
  },
];

describe("parseAgentStubs", () => {
  it("reads the answer of the backend", () => {
    expect(parseAgentStubs(PLAN)).toEqual(PLAN);
  });

  it("drops malformed agents and files", () => {
    expect(parseAgentStubs(null)).toEqual([]);
    expect(
      parseAgentStubs([
        { agent: 1, dir: "/d", files: [] },
        { agent: "a", dir: "/d", files: [{ path: "/p", action: "explode" }, { action: "write" }] },
      ]),
    ).toEqual([{ agent: "a", dir: "/d", files: [] }]);
  });
});

describe("helpers", () => {
  it("labels the actions", () => {
    expect(actionLabel({ path: "p", action: "write" })).toBe("New");
    expect(actionLabel({ path: "p", action: "update" })).toBe("Update");
    expect(actionLabel({ path: "p", action: "unchanged" })).toBe("Up to date");
    expect(actionLabel({ path: "p", action: "skip" })).toBe("Kept");
  });

  it("has work only for a new or updated file", () => {
    expect(hasWork(PLAN)).toBe(true);
    expect(hasWork([PLAN[1]])).toBe(false);
    expect(hasWork([])).toBe(false);
  });

  it("sums up an install", () => {
    expect(installSummary(PLAN)).toBe("Skills installed: 1 file written, 1 changed file kept");
    expect(installSummary([])).toBe("Skills installed: 0 files written");
  });
});

describe("SkillStubs", () => {
  let skills: SkillStubs;

  beforeEach(() => {
    tauri.reset();
    skills = Injector.create({ providers: [TauriBridge, SkillStubs] }).get(SkillStubs);
  });

  it("loads the plan without installing", async () => {
    tauri.answer("skill_stubs_plan", () => PLAN);
    await skills.load();
    expect(skills.plan()).toEqual(PLAN);
    expect(skills.upToDate()).toBe(false);
    expect(tauri.calls("skill_stubs_install")).toEqual([]);
  });

  it("installs, reports the outcome and reads the plan again", async () => {
    tauri.answer("skill_stubs_install", () => PLAN);
    tauri.answer("skill_stubs_plan", () => [
      { ...PLAN[0], files: [{ ...PLAN[0].files[0], action: "unchanged" }] },
    ]);
    await skills.install();
    expect(skills.message()).toBe("Skills installed: 1 file written, 1 changed file kept");
    expect(skills.upToDate()).toBe(true);
    expect(skills.busy()).toBe(false);
  });

  it("keeps the error of a failed call", async () => {
    tauri.answer("skill_stubs_plan", () => Promise.reject("no home"));
    await skills.load();
    expect(skills.error()).toBe("no home");
    expect(skills.plan()).toBeNull();
  });
});
