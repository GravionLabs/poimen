import { Injector, runInInjectionContext } from "@angular/core";
import { describe, expect, it, vi } from "vitest";
import { TauriBridge } from "./tauri";
import { WorktreeRuleAsks, toRuleRequest } from "./worktree-rule";

const data = {
  id: "w1",
  caller_name: "lead",
  repository: "/w/api",
  text: "claude go",
  limit: 4,
};

function setup(invoke = vi.fn().mockResolvedValue(undefined)) {
  const injector = Injector.create({
    providers: [{ provide: TauriBridge, useValue: { invoke } }],
  });
  const rules = runInInjectionContext(injector, () => new WorktreeRuleAsks());
  return { rules, invoke };
}

describe("WorktreeRuleAsks", () => {
  it("keeps one question per id until the server settles it", () => {
    const { rules } = setup();
    rules.handle({ kind: "agent.worktree_rule_requested", data } as never);
    rules.handle({ kind: "agent.worktree_rule_requested", data } as never);
    expect(rules.current()?.repository).toBe("/w/api");
    rules.handle({ kind: "agent.worktree_rule_resolved", data: { id: "w1" } } as never);
    expect(rules.current()).toBeNull();
  });

  it("ignores an event without what the dialog shows", () => {
    expect(toRuleRequest(null)).toBeNull();
    expect(toRuleRequest({ id: "w1", caller_name: "lead" })).toBeNull();
  });

  it("sends the limit with a yes only", async () => {
    const { rules, invoke } = setup();
    rules.handle({ kind: "agent.worktree_rule_requested", data } as never);
    await rules.answer("w1", true, 6);
    rules.handle({ kind: "agent.worktree_rule_requested", data } as never);
    await rules.answer("w1", false, 6);
    expect(invoke.mock.calls).toEqual([
      ["agent_worktree_rule_answer", { id: "w1", allow: true, limit: 6 }],
      ["agent_worktree_rule_answer", { id: "w1", allow: false, limit: undefined }],
    ]);
    expect(rules.current()).toBeNull();
  });

  it("shows why an answer failed and drops the settled question", async () => {
    const { rules } = setup(vi.fn().mockRejectedValue("not found"));
    rules.handle({ kind: "agent.worktree_rule_requested", data } as never);
    await rules.answer("w1", true, 4);
    expect(rules.error()).toBe("not found");
    expect(rules.current()).toBeNull();
  });
});
