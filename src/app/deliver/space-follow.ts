import { Injectable, computed, effect, inject, untracked } from "@angular/core";
import { FlowFollow } from "../core/flow-follow";
import { Machines } from "../core/machines";
import { flowSession, paneDir } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TokenTotalsService } from "../core/token-totals";
import { Subagents } from "../core/transcripts";
import { UiState } from "../core/ui-state";
import { Deliver } from "./deliver";

/**
 * Follows the open spaces: token totals, deliver loops and the subagents of the output panel.
 * It lives here because it needs `Deliver` and core imports no feature.
 */
@Injectable({ providedIn: "root" })
export class SpaceFollow {
  private readonly store = inject(SpacesStore);
  private readonly deliver = inject(Deliver);
  private readonly machines = inject(Machines);
  private readonly tokenTotals = inject(TokenTotalsService);
  private readonly ui = inject(UiState);
  private readonly flowFollow = inject(FlowFollow);
  private readonly subagents = inject(Subagents);

  /** What the open output panel follows (`FlowFollow`); `null` when hidden or without an agent. */
  private readonly subagentTarget = computed(
    () => {
      const pane = this.ui.panelOpen() ? this.flowFollow.pane() : undefined;
      const session = flowSession(pane);
      return pane && session ? { paneId: pane.terminal_id, session } : null;
    },
    { equal: (a, b) => a?.paneId === b?.paneId && a?.session === b?.session },
  );

  /** Starts following (call in an injection context); the returned function stops it. */
  start(): () => void {
    // Every view shows the hook status combined with the runs a pane started (#540).
    const status = effect(() => this.store.setStatusOf(this.deliver.paneStatus()));
    // Token totals of every agent pane with a transcript (#895).
    const totals = effect(() => {
      const panes = new Map<string, string>();
      for (const pane of this.store.panes().values()) {
        const session = flowSession(pane);
        // A machine that is not connected is not followed: its watch ends and restarts with it.
        if (session && !this.machines.blockedReason(pane.terminal_id)) {
          panes.set(pane.terminal_id, session);
        }
      }
      void this.tokenTotals.follow(panes);
    });
    // The deliver loops of the repositories of the open spaces (status files, watched, no polling).
    const stopDeliver = this.deliver.start();
    const loops = effect(() => {
      const dirs = this.store
        .snapshot()
        .terminals.map(paneDir)
        .filter((d): d is string => !!d);
      untracked(() => void this.deliver.watch(dirs));
    });
    // The output panel follows the active tab's agent (Claude Code, Copilot, Codex); nothing is watched while it is hidden.
    const subagents = effect(() => {
      const target = this.subagentTarget();
      untracked(() => void this.subagents.follow(target?.paneId ?? null, target?.session ?? null));
    });
    return () => {
      stopDeliver();
      for (const ref of [status, totals, loops, subagents]) ref.destroy();
    };
  }
}
