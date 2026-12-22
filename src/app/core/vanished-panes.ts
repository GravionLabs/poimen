import { Injectable, effect, inject, untracked } from "@angular/core";
import { EditorTabs, tabPaneId } from "./editor-tabs";
import { PromptDrafts } from "./prompt-drafts";
import { RemoteSpaces } from "./remote-spaces";
import { splitId, survivingLeaf, type Snapshot, type Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";

/** A pane that left the snapshot, and the leaf of its split tab that takes over its editor tab. */
export interface VanishedPane {
  paneId: string;
  successor?: string;
}

/**
 * The panes of `previous` that `current` no longer has. A pane of a machine counts only when that
 * machine is in `readMachines`: else its missing from the snapshot says nothing.
 */
export function vanishedPanes(
  previous: ReadonlyMap<string, Terminal>,
  current: Snapshot,
  readMachines: ReadonlySet<string>,
): VanishedPane[] {
  const alive = new Set(current.terminals.map((t) => t.terminal_id));
  return [...previous.values()]
    .filter((pane) => {
      const { machine } = splitId(pane.terminal_id);
      return !alive.has(pane.terminal_id) && (!machine || readMachines.has(machine));
    })
    .map((pane) => {
      const tab = current.tabs.find((t) => t.tab_id === pane.tab_id);
      const successor = survivingLeaf(tab, pane.terminal_id);
      return successor ? { paneId: pane.terminal_id, successor } : { paneId: pane.terminal_id };
    });
}

export function closedTabsNotice(count: number): string {
  return count === 1
    ? "1 tab was closed because its pane no longer exists."
    : `${count} tabs were closed because their panes no longer exist.`;
}

/**
 * The panes the app is closing or restarting itself: it hands their tabs over once the server
 * answered, so `followVanishedPanes` leaves them alone.
 *
 * A held pane stays held after the server answered: the effect runs later, with the next change
 * detection, and takes the id when it sees the pane leave the snapshot.
 */
@Injectable({ providedIn: "root" })
export class ClosingPanes {
  private readonly ids = new Set<string>();

  /** Whether the app closed `paneId` itself; a held pane is taken only once. */
  take(paneId: string): boolean {
    return this.ids.delete(paneId);
  }

  /** Holds `paneIds`; call the returned function only when the server refused the command. */
  hold(paneIds: readonly string[]): () => void {
    paneIds.forEach((id) => this.ids.add(id));
    return () => paneIds.forEach((id) => this.ids.delete(id));
  }
}

/**
 * Closes the tabs of panes that left the snapshot (another client or the server ended them) and
 * says so; drops the prompt draft of every pane that left it. Call it in an injection context.
 */
export function followVanishedPanes(notify: (message: string) => void): void {
  const store = inject(SpacesStore);
  const editor = inject(EditorTabs);
  const remote = inject(RemoteSpaces);
  const closing = inject(ClosingPanes);
  const drafts = inject(PromptDrafts);
  let previous: ReadonlyMap<string, Terminal> = new Map();
  effect(() => {
    const panes = store.panes();
    untracked(() => {
      // Lost or failed: keep the last good panes and compare again with the next read.
      if (store.connectionError() !== null) return;
      const gone = vanishedPanes(previous, store.all(), remote.readMachines());
      previous = panes;
      let closed = 0;
      for (const { paneId, successor } of gone) {
        drafts.set(paneId, "");
        if (closing.take(paneId)) continue;
        closed += [...editor.openIds()].filter(
          (id) => tabPaneId(id) === paneId && !(successor && id === paneId),
        ).length;
        editor.closePane(paneId, successor);
      }
      if (closed > 0) notify(closedTabsNotice(closed));
    });
  });
}
