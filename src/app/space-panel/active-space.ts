import { Injectable, computed, effect, inject, signal } from "@angular/core";
import { EditorTabs, changesDir, spaceOfTab, tabPaneId } from "../core/editor-tabs";
import { spaceContaining, type Space } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";

/**
 * The space the space panel shows (ADR 0023): the one of the focused group's active tab. A tab
 * without a space (file preview, Settings, GitHub, Runs, Scripts) and no tab leave it unchanged.
 */
@Injectable({ providedIn: "root" })
export class ActiveSpace {
  private readonly editor = inject(EditorTabs);
  private readonly store = inject(SpacesStore);
  private readonly id = signal<string | null>(null);

  /** `undefined` until a tab set one, and again when that space is closed. */
  readonly space = computed((): Space | undefined =>
    this.store.all().spaces.find((s) => s.space_id === this.id()),
  );

  constructor() {
    effect(() => {
      const id = this.spaceOfActiveTab();
      if (id) this.id.set(id);
    });
  }

  private spaceOfActiveTab(): string | undefined {
    const tab = this.editor.activeId();
    if (tab === null) return undefined;
    const dir = changesDir(tab);
    // A Changes tab shows a directory of this machine.
    if (dir !== null) return spaceContaining(this.store.snapshot(), dir);
    const paneId = tabPaneId(tab);
    if (paneId !== null) return this.store.panes().get(paneId)?.space_id;
    return spaceOfTab(tab) ?? undefined;
  }
}
