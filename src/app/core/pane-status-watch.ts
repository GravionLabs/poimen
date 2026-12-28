import { Injectable, computed, effect, inject, untracked } from "@angular/core";
import { AgentSeen } from "./agent-seen";
import { Attention, paneMarks } from "./attention";
import { DockBadge } from "./dock-badge";
import { EditorTabs } from "./editor-tabs";
import { NotificationCenter } from "./notification-center";
import { Presence } from "./presence";
import type { AgentStatus } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { StatusAlerts } from "./status-alerts";

/** What the watch needs from the window and from features, which core does not know. */
export interface PaneStatusHooks {
  /** The statuses of the panes, for the runs a user started. */
  observeRuns(statuses: ReadonlyMap<string, AgentStatus>): void;
  /** Space and name of a pane, for a notification. */
  title(paneId: string): string;
  /** A click on a system notification. */
  open(paneId: string): void;
}

/** Watches the status of the panes: marks, runs, notifications and alerts. */
@Injectable({ providedIn: "root" })
export class PaneStatusWatch {
  private readonly store = inject(SpacesStore);
  private readonly editor = inject(EditorTabs);
  private readonly presence = inject(Presence);
  private readonly attention = inject(Attention);
  private readonly agentSeen = inject(AgentSeen);
  private readonly center = inject(NotificationCenter);
  private readonly alerts = inject(StatusAlerts);

  /** Active tab of each editor group, while the user is present (#1030). */
  private readonly viewedPanes = computed(() =>
    this.presence.whenPresent(this.editor.groups().flatMap((g) => g.activeId ?? [])),
  );

  constructor() {
    // For its effect: the dock badge follows `Attention.count`.
    inject(DockBadge);
  }

  /** Starts watching (call in an injection context); the returned function stops it. */
  start(hooks: PaneStatusHooks): () => void {
    const title = (id: string) => hooks.title(id);
    // Marks follow the server's statuses; the active tab of each group counts as viewed.
    const marks = effect(() => {
      const panes = this.store.panes();
      const viewed = this.viewedPanes();
      const statuses = new Map([...panes].map(([id, pane]) => [id, pane.agent_status] as const));
      untracked(() => {
        const observed = this.attention.observe(statuses, viewed, Date.now(), ...paneMarks(panes));
        hooks.observeRuns(statuses);
        // A done agent the user looks at is acknowledged on the server (#1369).
        this.agentSeen.observe(panes, viewed);
        this.center.record(observed, title, Date.now());
        this.center.observeSilent(
          new Map([...panes].map(([id, pane]) => [id, pane.agent_silent_since] as const)),
          title,
          Date.now(),
        );
        this.alerts.report(observed, viewed, (id) => hooks.open(id));
      });
    });
    return () => marks.destroy();
  }
}
