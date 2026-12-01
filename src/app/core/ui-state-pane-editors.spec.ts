import { Injector } from "@angular/core";
import { describe, expect, it } from "vitest";
import { UI_STATE_KEY, UI_STORAGE, UiState, parseLayout, type UiStorage } from "./ui-state";

function fakeStorage(initial?: string): UiStorage & { data: Map<string, string> } {
  const data = new Map<string, string>();
  if (initial !== undefined) data.set(UI_STATE_KEY, initial);
  return {
    data,
    getItem: (key) => data.get(key) ?? null,
    setItem: (key, value) => void data.set(key, value),
  };
}

const stateOn = (storage: UiStorage | null) =>
  Injector.create({
    providers: [{ provide: UI_STORAGE, useValue: storage }, UiState],
  }).get(UiState);

describe("pane editors of the layout (#1407)", () => {
  it("keeps a stored pane editor as it was written", () => {
    const raw = JSON.stringify({
      paneEditors: {
        p1: {
          root: "/work/alpha",
          files: [
            { path: "src/a.ts", pinned: true },
            { path: "README.md", pinned: false },
          ],
          active: "README.md",
          expanded: ["src"],
          treeWidth: 300,
          scroll: { "README.md": 120 },
        },
      },
    });
    expect(parseLayout(raw).paneEditors).toEqual({
      p1: {
        root: "/work/alpha",
        files: [
          { path: "src/a.ts", pinned: true },
          { path: "README.md", pinned: false },
        ],
        active: "README.md",
        expanded: ["src"],
        treeWidth: 300,
        scroll: { "README.md": 120 },
      },
    });
  });

  it("drops what is inconsistent and keeps the rest", () => {
    const raw = JSON.stringify({
      paneEditors: {
        noRoot: { root: "", files: [] },
        notAnObject: "x",
        mixed: {
          root: "/work/alpha",
          files: [
            { path: "../escape.ts" },
            { path: "/absolute.ts" },
            { path: "a.md" },
            { path: "a.md", pinned: true },
          ],
          active: "gone.md",
          expanded: ["/x", "src"],
          treeWidth: 9000,
          scroll: { "a.md": -1, "gone.md": 3 },
        },
      },
    });
    expect(parseLayout(raw).paneEditors).toEqual({
      mixed: {
        root: "/work/alpha",
        files: [{ path: "a.md", pinned: false }],
        active: null,
        expanded: ["src"],
        treeWidth: 600,
        scroll: {},
      },
    });
  });

  it("is absent when no pane editor is stored", () => {
    expect(parseLayout(JSON.stringify({ paneEditors: {} })).paneEditors).toBeUndefined();
  });

  it("drops the entries of closed panes and saves only then", () => {
    const stored = {
      root: "/work/alpha",
      files: [],
      active: null,
      expanded: [],
      treeWidth: 240,
      scroll: {},
    };
    const storage = fakeStorage(JSON.stringify({ paneEditors: { p1: stored, p2: stored } }));
    const state = stateOn(storage);
    state.paneEditors.prune(["p1", "p2"]);
    expect(storage.data.get(UI_STATE_KEY)).toBe(
      JSON.stringify({ paneEditors: { p1: stored, p2: stored } }),
    );

    state.paneEditors.prune(["p1"]);
    expect(Object.keys(state.paneEditors.stored())).toEqual(["p1"]);
    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!).paneEditors).toEqual({ p1: stored });
  });
});
