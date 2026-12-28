import { Injectable, inject } from "@angular/core";
import { EditorTabs } from "./editor-tabs";
import { paneTitle, type Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { openAtFor } from "./tab-place";

/** The tabs of panes: looking a pane up and opening its tab where its layout says. */
@Injectable({ providedIn: "root" })
export class PaneTabs {
  private readonly store = inject(SpacesStore);
  private readonly editor = inject(EditorTabs);
  /** Last known state of each opened pane, kept when the server drops the pane. */
  private readonly known = new Map<string, Terminal>();

  pane(id: string): Terminal | undefined {
    return this.store.panes().get(id) ?? this.known.get(id);
  }

  /** Space and name of a pane, as its tab shows them. */
  title(id: string): string {
    const pane = this.pane(id);
    return pane ? paneTitle(this.store.all(), pane) : id;
  }

  /** Opens the tab of a pane by id; a pane the server no longer has is ignored. */
  openById(paneId: string): void {
    const pane = this.pane(paneId);
    if (pane) this.open(pane);
  }

  /** Single click previews, a double click pins; an open pane is only activated. */
  open(pane: Terminal, pin = false): void {
    this.openIn(pane, pin, new Set());
  }

  /**
   * Opens `pane` in the editor group its layout tab names (#657). The pane the placement is
   * relative to is opened first, so "claude left, Terminal right" works from any tab.
   */
  private openIn(pane: Terminal, pin: boolean, seen: Set<string>): void {
    this.known.set(pane.terminal_id, pane);
    seen.add(pane.terminal_id);
    const snapshot = this.store.all();
    const tab = snapshot.tabs.find((t) => t.tab_id === pane.tab_id);
    const at = openAtFor(snapshot, tab);
    if (!at || this.editor.groupOf(pane.terminal_id)) {
      this.editor.open(pane.terminal_id, pin);
      return;
    }
    const anchor = at.place?.ofPaneId ?? at.besidePaneId;
    const anchorPane = anchor ? this.pane(anchor) : undefined;
    if (anchor && anchorPane && !this.editor.groupOf(anchor) && !seen.has(anchor)) {
      this.openIn(anchorPane, true, seen);
    }
    this.editor.openAt(pane.terminal_id, at, pin);
  }
}
