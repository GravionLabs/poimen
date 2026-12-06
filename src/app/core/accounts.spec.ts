import { describe, expect, it } from "vitest";
import { accountChoice, accountOptions, parseAccounts } from "./accounts";
import { tabMarks, withAccount } from "./agent-priority";
import { parseSettings } from "./settings";
import type { Terminal } from "./snapshot";

const ACCOUNTS = [
  { agent: "claude", name: "work", dir: "~/.claude-work" },
  { agent: "claude", name: "home", dir: "/opt/c" },
  { agent: "codex", name: "x", dir: "/x" },
];

describe("accounts (#1351)", () => {
  it("parses the accounts of the settings and skips malformed entries", () => {
    expect(parseAccounts([...ACCOUNTS, { agent: "claude", name: "" }, 3, null])).toEqual(ACCOUNTS);
    expect(parseAccounts(undefined)).toEqual([]);
    expect(parseSettings({ accounts: ACCOUNTS }).accounts).toEqual(ACCOUNTS);
    expect(parseSettings({}).accounts).toEqual([]);
  });

  it("offers the default directory first, then the accounts of the agent", () => {
    expect(accountOptions(ACCOUNTS, "claude")).toEqual([
      { label: "Default", value: "" },
      { label: "work (~/.claude-work)", value: "work" },
      { label: "home (/opt/c)", value: "home" },
    ]);
    expect(accountOptions(ACCOUNTS, "copilot")).toEqual([]);
  });

  it("starts with an account only when one is picked", () => {
    expect(accountChoice("claude", "work")).toEqual({ agent: "claude", name: "work" });
    expect(accountChoice("claude", "")).toBeNull();
    expect(accountChoice("claude", null)).toBeNull();
  });

  it("names the account in the tab tooltip", () => {
    expect(withAccount("Tab", undefined)).toBe("Tab");
    const pane = { terminal_id: "p1", agent_status: "idle", account: "work" } as Terminal;
    expect(tabMarks("Tab", pane, 0)).toBe("Tab · account work");
    expect(tabMarks("Tab", { ...pane, agent_silent_since: 0 }, 60_000)).toBe(
      "Tab · account work · silent 1m",
    );
  });
});
