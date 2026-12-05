import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { agentMonogram, derivedMonogram, HARNESS_MONOGRAMS, HOOK_AGENTS } from "./backend";
import { paneKindIcon, paneKindLabel, paneModelTier } from "./pane-kind";
import type { Terminal } from "./snapshot";

const pane = (over: Partial<Terminal>): Terminal => ({ terminal_id: "t1", ...over }) as Terminal;
const hooks = (kind: string): Terminal => pane({ agent: kind, hook_agent: kind });

describe("pane kind icon (#1215)", () => {
  it("is the shell icon for a shell", () => {
    expect(paneKindIcon(pane({}))).toBe("terminal");
    expect(paneKindIcon(undefined)).toBe("terminal");
  });

  it("is the glyph of a known agent and a monogram badge for the others", () => {
    const kinds = [...HOOK_AGENTS.map((a) => a.kind), "codex", "opencode"];
    expect(kinds.map((k) => paneKindIcon(hooks(k)))).toEqual([
      "agentClaude",
      "agentCopilot",
      "agent:GM",
      "agentCodex",
      "agentOpencode",
    ]);
    expect(Object.keys(HARNESS_MONOGRAMS)).toEqual(["codex", "opencode"]);
  });

  it("is the shell icon for a pane with only a program status (#1314)", () => {
    const shell = pane({
      agent: "deliver",
      agent_status: "blocked",
      agent_kind: "question",
    });
    expect(paneKindIcon(shell)).toBe("terminal");
    expect(paneKindLabel(shell, false)).toBe("Terminal");
    expect(paneKindLabel({ ...shell, agent_title: "Deliver M016" }, true)).toBe(
      "Deliver M016 · Read-only",
    );
  });

  it("keeps the hook agent's badge while a program status is active (#1314)", () => {
    const claude = pane({
      agent: "deliver",
      hook_agent: "claude",
      agent_status: "working",
      agent_title: "Deliver M016",
    });
    expect(paneKindIcon(claude)).toBe("agentClaude");
    expect(paneKindLabel(claude, false)).toBe("Claude Code");
  });

  it("derives the badge for a harness without a monogram, generic icon when nothing is usable", () => {
    expect(paneKindIcon(hooks("aider"))).toBe("agent:AI");
    expect(paneKindIcon(hooks("kilo-code"))).toBe("agent:KC");
    expect(paneKindIcon(hooks("---"))).toBe("agent");
  });

  it("derives a monogram from the display name for a harness without one", () => {
    expect(agentMonogram("aider", ["aider"])).toBe("AI");
    expect(agentMonogram("aider")).toBeUndefined();
    expect(derivedMonogram("Aider")).toBe("AI");
    expect(derivedMonogram("Kilo Code")).toBe("KC");
    expect(derivedMonogram("---")).toBe("?");
  });

  it("names the kind and the mode in the tooltip", () => {
    expect(paneKindLabel(hooks("claude"), false)).toBe("Claude Code");
    expect(paneKindLabel(hooks("claude"), true)).toBe("Claude Code · Read-only");
    expect(paneKindLabel(pane({}), true)).toBe("Terminal · Read-only");
  });

  it("shows the lock only on a read-only tab, next to the kind icon", () => {
    const html = readFileSync("src/app/app.html", "utf8");
    expect(html).toContain("[readOnly]=\"editor.mode(tab.id) !== 'control'\"");
    const head = readFileSync("src/app/tab-head/tab-head.html", "utf8");
    expect(head).toMatch(/@if \(readOnly\) \{\s*<app-icon class="lock" name="lock"/);
    expect(head).toContain('<app-icon [name]="icon" [size]="16" [label]="kind" />');
  });
});

describe("pane kind icon of a known agent (#1432, #1707)", () => {
  it("is a distinct glyph per known agent, named by the agent", () => {
    const kinds = ["claude", "copilot", "opencode", "codex"];
    expect(kinds.map((k) => paneKindIcon(hooks(k)))).toEqual([
      "agentClaude",
      "agentCopilot",
      "agentOpencode",
      "agentCodex",
    ]);
    expect(kinds.map((k) => paneKindLabel(hooks(k), false))).toEqual([
      "Claude Code",
      "GitHub Copilot CLI",
      "OpenCode",
      "Codex",
    ]);
  });

  it("keeps the monogram of an unknown agent and the shell icon", () => {
    expect(paneKindIcon(hooks("gemini"))).toBe("agent:GM");
    expect(paneKindIcon(hooks("aider"))).toBe("agent:AI");
    expect(paneKindIcon(hooks("---"))).toBe("agent");
    expect(paneKindIcon(pane({}))).toBe("terminal");
    expect(paneKindIcon(pane({ agent: "claude" }))).toBe("terminal");
  });
});

describe("model tier of a pane (#1397)", () => {
  it("names agent, model and tier in the label, keeping Read-only", () => {
    const claude = { ...hooks("claude"), model: "claude-opus-5-5" };
    expect(paneModelTier(claude)).toBe(3);
    expect(paneKindLabel(claude, false)).toBe("Claude Code · Opus 5.5 · large");
    expect(paneKindLabel(claude, true)).toBe("Claude Code · Opus 5.5 · large · Read-only");
    expect(paneModelTier({ ...claude, model: "claude-haiku-4-5[1m]" })).toBe(1);
  });

  it("shows nothing for no model, an unknown model and a shell", () => {
    expect(paneModelTier(hooks("claude"))).toBeUndefined();
    expect(paneModelTier({ ...hooks("claude"), model: "gpt-5" })).toBeUndefined();
    expect(paneKindLabel({ ...hooks("claude"), model: "gpt-5" }, false)).toBe("Claude Code");
    const shell = pane({ model: "claude-opus-5-5" });
    expect(paneModelTier(shell)).toBeUndefined();
    expect(paneKindLabel(shell, false)).toBe("Terminal");
  });
});
