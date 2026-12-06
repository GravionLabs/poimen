import { signal } from "@angular/core";
import { describe, expect, it } from "vitest";
import { cardMenuGroups } from "./card-menu";
import { sidebarMenuItems, spaceMenuGroups } from "./sidebar-menu";

/** The space menu as the sidebar builds it: headings and labels, a heading as `── name ──`. */
function menu(opts: {
  repo: boolean;
  local: boolean;
  dir?: boolean;
  blocked?: string | null;
  editorBlocked?: string;
}): string[] {
  const builtin = sidebarMenuItems(
    "workspace",
    opts.repo,
    false,
    opts.blocked ?? null,
    false,
    opts.local ? false : null,
    null,
    opts.local ? null : "remote",
  ).map((g) => ({
    ...g,
    items: g.items.map((i) =>
      i.action === "open-in-editor" && opts.editorBlocked
        ? { ...i, disabled: opts.editorBlocked }
        : i,
    ),
  }));
  const card = cardMenuGroups(opts.local ? "s1" : "box::s1", {
    ui: {
      hiddenDetails: signal<readonly string[]>([]),
      setDetailsHidden: () => undefined,
    },
    dir: () => (opts.dir === false ? undefined : "/work/app"),
    repo: () => (opts.repo ? "/work/app/.git" : undefined),
    configure: () => undefined,
  });
  return spaceMenuGroups(builtin, card, opts.blocked ?? null).flatMap((g, i) => [
    ...(i > 0 ? [g.label ? `── ${g.label} ──` : "──────"] : []),
    ...g.items.map((e) => e.label),
  ]);
}

describe("spaceMenuGroups (#1778)", () => {
  it("orders a local repository space by purpose, Close space last and alone", () => {
    expect(menu({ repo: true, local: true })).toEqual([
      "New pane",
      "New space…",
      "New worktree space…",
      "Resume session...",
      "── Repository ──",
      "Show changes",
      "Start task from issue…",
      "Clean up merged tasks",
      "Open in editor",
      "Copy path",
      "Change color…",
      "── Space ──",
      "Configure space...",
      "Rename space...",
      "Pin space",
      "Hide details",
      "──────",
      "Close space",
    ]);
  });

  it("calls the group of a space without a repository Folder", () => {
    expect(menu({ repo: false, local: true })).toEqual([
      "New pane",
      "New space…",
      "Resume session...",
      "── Folder ──",
      "Open in editor",
      "Copy path",
      "── Space ──",
      "Configure space...",
      "Rename space...",
      "Pin space",
      "Hide details",
      "──────",
      "Close space",
    ]);
  });

  it("leaves Configure and Pin out of a remote space without an empty group", () => {
    expect(menu({ repo: false, local: false, dir: false })).toEqual([
      "New pane",
      "New space…",
      "New worktree space…",
      "Resume session...",
      "── Folder ──",
      "Open in editor",
      "── Space ──",
      "Rename space...",
      "Hide details",
      "──────",
      "Close space",
    ]);
  });

  it("keeps the reason of Open in editor and disables every entry of an offline machine", () => {
    const groups = (blocked: string | null, editorBlocked?: string) =>
      spaceMenuGroups(
        sidebarMenuItems("workspace", false, false, blocked).map((g) => ({
          ...g,
          items: g.items.map((i) =>
            i.action === "open-in-editor" && editorBlocked ? { ...i, disabled: editorBlocked } : i,
          ),
        })),
        [],
        blocked,
      ).flatMap((g) => g.items);
    const editor = groups(null, "no ssh support").find((i) => i.id === "open-in-editor");
    expect(editor?.disabled).toBe("no ssh support");
    expect(groups("lab is offline").every((i) => i.disabled === "lab is offline")).toBe(true);
  });
});
