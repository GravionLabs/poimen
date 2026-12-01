import { describe, expect, it } from "vitest";
import { PaneEditorState } from "./pane-editor-state";

const stored = {
  root: "/work/alpha",
  files: [
    { path: "src/a.ts", pinned: true },
    { path: "gone.md", pinned: false },
    { path: "README.md", pinned: false },
  ],
  active: "gone.md",
  expanded: ["src"],
  treeWidth: 320,
  scroll: { "src/a.ts": 40, "gone.md": 10 },
};

describe("pane editor layout restore (#1407)", () => {
  it("drops a file that no longer exists and falls back to the first tab", async () => {
    const state = new PaneEditorState();
    state.root.set("/work/alpha");
    await state.restore("/work/alpha", stored, async (path) => !path.endsWith("gone.md"));

    expect(state.files()).toEqual([
      { path: "/work/alpha/src/a.ts", pinned: true },
      { path: "/work/alpha/README.md", pinned: false },
    ]);
    expect(state.file()).toBe("/work/alpha/src/a.ts");
    expect([...state.tree().expanded()]).toEqual(["src"]);
    expect(state.treeWidth()).toBe(320);
    expect(state.scrollOf("/work/alpha/src/a.ts")).toBe(40);
    expect(state.scrollOf("/work/alpha/gone.md")).toBeNull();
    expect(state.ready()).toBe(true);
  });

  it("stores nothing before it is restored, then the layout it restored", async () => {
    const state = new PaneEditorState();
    state.root.set("/work/alpha");
    expect(state.stored()).toBeNull();
    await state.restore("/work/alpha", undefined, async () => true);
    expect(state.stored()).toEqual({
      root: "/work/alpha",
      files: [],
      active: null,
      expanded: [],
      treeWidth: 240,
      scroll: {},
    });
  });

  it("stores paths relative to the root, with the scroll position of each file", async () => {
    const state = new PaneEditorState();
    state.root.set("/work/alpha");
    await state.restore("/work/alpha", stored, async () => true);
    state.setScroll("/work/alpha/README.md", 75.6);

    expect(state.stored()).toEqual({
      root: "/work/alpha",
      files: [
        { path: "src/a.ts", pinned: true },
        { path: "gone.md", pinned: false },
        { path: "README.md", pinned: false },
      ],
      active: "gone.md",
      expanded: ["src"],
      treeWidth: 320,
      scroll: { "src/a.ts": 40, "gone.md": 10, "README.md": 76 },
    });
  });
});
