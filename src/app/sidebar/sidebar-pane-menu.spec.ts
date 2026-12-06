import { describe, expect, it } from "vitest";
import type { Terminal } from "../core/snapshot";
import type { Snippet } from "../core/snippets-model";
import { snippetMenuGroup } from "./snippet-menu";
import { paneMenuGroups, sidebarMenuItems } from "./sidebar-menu";

const tests: Snippet = {
  label: "tests",
  text: "cargo test",
  enter: true,
  target: "terminal",
};
const agent = { terminal_id: "t2", agent: "claude" } as Terminal;

/** The pane menu as the sidebar builds it: headings and labels, a heading as `── name ──`. */
function menu(opts: { snippets?: boolean; blocked?: string | null; resumeBlocked?: string }) {
  const builtin = sidebarMenuItems(
    "pane",
    false,
    true,
    opts.blocked ?? null,
    true,
    null,
    opts.resumeBlocked ?? null,
    null,
    null,
  );
  const snippets = opts.snippets ? snippetMenuGroup([tests], agent) : null;
  return paneMenuGroups(builtin, snippets).flatMap((g, i) => [
    ...(i > 0 ? [g.label ? `── ${g.label} ──` : "──────"] : []),
    ...g.items.map((e) => e.label),
  ]);
}

describe("paneMenuGroups (#1779)", () => {
  it("groups a pane by purpose, Close pane alone at the end", () => {
    expect(menu({})).toEqual([
      "Mark as unread",
      "Split right",
      "Split down",
      "── Agent ──",
      "Start agent...",
      "Resume session...",
      "── Pane ──",
      "Rename...",
      "Open editor",
      "Restart terminal on the new host...",
      "──────",
      "Close pane...",
    ]);
  });

  it("puts the snippets before Close pane, under their heading", () => {
    expect(menu({ snippets: true })).toEqual([
      "Mark as unread",
      "Split right",
      "Split down",
      "── Agent ──",
      "Start agent...",
      "Resume session...",
      "── Pane ──",
      "Rename...",
      "Open editor",
      "Restart terminal on the new host...",
      "── Snippets ──",
      "tests",
      "──────",
      "Close pane...",
    ]);
  });

  it("leaves out an empty group when the optional entries are missing", () => {
    const builtin = sidebarMenuItems("pane", false, false, null, false, null, "remote", null, null);
    expect(paneMenuGroups(builtin, null).map((g) => g.id)).toEqual([
      "top",
      "agent",
      "pane",
      "close",
    ]);
    expect(
      paneMenuGroups(builtin, null)
        .flatMap((g) => g.items)
        .find((i) => i.id === "resume-session")?.disabled,
    ).toBe("remote");
  });

  it("disables every entry of an offline machine with its reason", () => {
    const groups = paneMenuGroups(
      sidebarMenuItems("pane", false, true, "offline", true, null, null, null, null),
      null,
    );
    const items = groups.flatMap((g) => g.items);
    expect(items.length).toBeGreaterThan(0);
    expect(items.every((i) => i.disabled === "offline")).toBe(true);
  });
});
