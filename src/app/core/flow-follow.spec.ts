import { describe, expect, it } from "vitest";
import { resolveFlowPane } from "./flow-follow";
import type { Terminal } from "./snapshot";

const t = (id: string, over: Partial<Terminal> = {}): Terminal => ({
  terminal_id: id,
  tab_id: "t",
  space_id: "s",
  agent_status: "idle",
  ...over,
});
const claude = (id: string, since?: number) =>
  t(id, {
    agent: "claude",
    ...(since === undefined ? {} : { agent_status_since: since }),
  });

describe("resolveFlowPane", () => {
  const a = claude("a", 1);
  const b = claude("b", 5);
  const shell = t("sh");

  it("takes the active agent pane", () => {
    expect(resolveFlowPane(a, [a, b], "b")).toBe(a);
  });
  it("takes the agent active last while a shell is active", () => {
    expect(resolveFlowPane(shell, [a, b], "a")).toBe(a);
  });
  it("takes the latest status change without a last active agent", () => {
    expect(resolveFlowPane(shell, [a, b], undefined)).toBe(b);
    expect(resolveFlowPane(shell, [a, b], "gone")).toBe(b);
  });
  it("a pick wins until it is gone", () => {
    expect(resolveFlowPane(shell, [a, b], "b", "a")).toBe(a);
    expect(resolveFlowPane(shell, [a, b], "b", "gone")).toBe(b);
  });
  it("is undefined without an agent", () => {
    expect(resolveFlowPane(shell, [], undefined)).toBeUndefined();
    expect(resolveFlowPane(undefined, [], undefined)).toBeUndefined();
  });
});
