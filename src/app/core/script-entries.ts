import { Injectable, computed, inject, signal } from "@angular/core";
import { EditorTabs } from "./editor-tabs";
import {
  focusedScriptSpace,
  type ScriptList,
  type ScriptPlace,
  type ScriptRow,
  type ScriptSpace,
  type ScriptsChanged,
} from "./scripts";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

/** A script the palette offers: a valid one that counts (a project script hides a user one). */
export interface ScriptEntry {
  row: ScriptRow;
  place: ScriptPlace;
}

/**
 * The scripts of the focused space and of the user, for the palette (#1094): project and user
 * scripts with the precedence of the Scripts tab, invalid and hidden ones left out. A remote
 * space has none (#1097). The space is the one the Scripts tab shows, so it is the same while a
 * file preview is the active tab.
 */
@Injectable({ providedIn: "root" })
export class ScriptEntries {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly tabs = inject(EditorTabs, { optional: true });
  private readonly list = signal<ScriptList | null>(null);
  /** The list of the focused space as last read; `null` before the first read or without a space. */
  readonly listing = this.list.asReadonly();
  private dir: string | undefined;
  private listening = false;
  private seq = 0;

  /** The focused space, or `null` when none is. */
  readonly space = computed<ScriptSpace | null>(() =>
    focusedScriptSpace(
      [this.tabs?.lastSpaceTab() ?? null, ...(this.tabs?.groups().map((g) => g.activeId) ?? [])],
      this.store.all().spaces,
      this.store.panes(),
    ),
  );

  readonly entries = computed<ScriptEntry[]>(() => {
    const list = this.list();
    if (!list) return [];
    const counts = (row: ScriptRow) => row.errors.length === 0 && row.hidden === null;
    return [
      ...list.project.filter(counts).map((row): ScriptEntry => ({ row, place: "project" })),
      ...list.user.filter(counts).map((row): ScriptEntry => ({ row, place: "user" })),
    ].sort((a, b) => a.row.name.localeCompare(b.row.name));
  });

  /** Reads the scripts of the focused space again (the palette opens; a file may have changed). */
  async reload(): Promise<void> {
    const space = this.space();
    const dir = space && !space.remote ? space.dir : undefined;
    this.dir = dir;
    const seq = ++this.seq;
    if (dir === undefined) {
      this.list.set(null);
      return;
    }
    if (!this.listening) {
      this.listening = true;
      void this.bridge.listen<ScriptsChanged>("scripts", (e) => {
        if (e.dir === this.dir) void this.reload();
      });
    }
    try {
      const list = await this.bridge.invoke<ScriptList>("scripts_list", { dir });
      if (seq === this.seq) this.list.set(list);
    } catch {
      if (seq === this.seq) this.list.set(null);
    }
  }
}
