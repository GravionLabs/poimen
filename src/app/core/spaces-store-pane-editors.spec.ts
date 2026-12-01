import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { StoredPaneEditor } from "./pane-editor-layouts";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";
import { UI_STORAGE, UiState } from "./ui-state";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const stored: StoredPaneEditor = {
  root: "/work/alpha",
  files: [],
  active: null,
  expanded: [],
  treeWidth: 240,
  scroll: {},
};

describe("pane editors on each snapshot (#1407)", () => {
  beforeEach(() => {
    tauri.reset();
    tauri.answer("snapshot", () => ({
      spaces: [{ space_id: "w1", label: "One", number: 1, agent_status: "idle" }],
      tabs: [{ tab_id: "w1:t1", space_id: "w1", label: "main", number: 1, agent_status: "idle" }],
      terminals: [{ terminal_id: "t1", tab_id: "w1:t1", space_id: "w1", agent_status: "idle" }],
    }));
  });

  it("forgets the stored layout of a pane that is no longer in the snapshot", async () => {
    const injector = Injector.create({
      providers: [TauriBridge, SpacesStore, { provide: UI_STORAGE, useValue: null }, UiState],
    });
    const ui = injector.get(UiState);
    ui.paneEditors.set("t1", stored);
    ui.paneEditors.set("t-closed", stored);

    await injector.get(SpacesStore).refresh();

    expect(Object.keys(ui.paneEditors.stored())).toEqual(["t1"]);
    injector.destroy();
  });
});
