import { Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { EditorTabs, spaceOfTab, tabPaneId } from "./editor-tabs";
import { SpacesStore } from "./spaces-store";
import { rowName, statusText, supportsFlow, type Terminal } from "./snapshot";

/**
 * The agent pane the Flow tab follows (#1694): the one picked, else the active tab's pane when it
 * is a supported agent, else the one of the space that was active last, else the one whose status
 * changed last. `agents` are the space's supported agent panes; `undefined` when there is none.
 */
export function resolveFlowPane(
  active: Terminal | undefined,
  agents: readonly Terminal[],
  lastActiveId: string | undefined,
  pickedId: string | null = null,
): Terminal | undefined {
  const byId = (id: string | null | undefined) => agents.find((a) => a.terminal_id === id);
  const picked = byId(pickedId);
  if (picked) return picked;
  if (active && supportsFlow(active)) return active;
  const last = byId(lastActiveId);
  if (last) return last;
  let latest: Terminal | undefined;
  for (const agent of agents) {
    if (!latest || (agent.agent_status_since ?? 0) > (latest.agent_status_since ?? 0)) {
      latest = agent;
    }
  }
  return latest;
}

/** Name and status of an agent pane, for the Flow header's picker. */
export function flowPaneLabel(pane: Terminal): string {
  const status = statusText(pane) ?? pane.agent_status;
  return `${rowName(pane)} · ${status}`;
}

/** Which agent pane of the active space the output panel's Flow tab follows; in memory only. */
@Injectable({ providedIn: "root" })
export class FlowFollow {
  private readonly editor = inject(EditorTabs);
  private readonly store = inject(SpacesStore);
  private readonly lastActive = signal<ReadonlyMap<string, string>>(new Map());
  private readonly picked = signal<string | null>(null);

  /** The pane of the active tab (a pane, or the pane of its flow, files or changes tab). */
  readonly activePane = computed((): Terminal | undefined => {
    const active = this.editor.activeId();
    const id = active === null ? null : tabPaneId(active);
    return id ? this.store.panes().get(id) : undefined;
  });

  /** The space of the active tab; `null` for a tab of no space. */
  readonly spaceId = computed((): string | null => {
    const active = this.editor.activeId();
    return (active !== null && spaceOfTab(active)) || this.activePane()?.space_id || null;
  });

  /** The supported agent panes of that space. */
  readonly agents = computed((): Terminal[] => {
    const space = this.spaceId();
    if (space === null) return [];
    return [...this.store.panes().values()].filter((p) => p.space_id === space && supportsFlow(p));
  });

  /** The followed pane. */
  readonly pane = computed(() => {
    const space = this.spaceId();
    return resolveFlowPane(
      this.activePane(),
      this.agents(),
      space === null ? undefined : this.lastActive().get(space),
      this.picked(),
    );
  });

  /** The name of the active space, for the empty text. */
  readonly spaceLabel = computed(() => {
    const space = this.spaceId();
    return this.store.snapshot().spaces.find((s) => s.space_id === space)?.label ?? space ?? "";
  });

  constructor() {
    // An agent tab that becomes active is the last one of its space and ends a pick.
    // Keyed by id, so a status update of the same pane does not end a pick.
    const activeAgent = computed((): string | null => {
      const pane = this.activePane();
      return pane && supportsFlow(pane) ? `${pane.space_id}\n${pane.terminal_id}` : null;
    });
    effect(() => {
      const key = activeAgent();
      if (key === null) return;
      const [space, id] = key.split("\n") as [string, string];
      untracked(() => {
        this.picked.set(null);
        this.lastActive.update((m) => new Map(m).set(space, id));
      });
    });
  }

  /** Follows `paneId` until another agent tab becomes active. */
  pick(paneId: string): void {
    this.picked.set(paneId);
  }
}
