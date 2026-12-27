import { Injectable, computed, signal } from "@angular/core";
import {
  agentKind,
  isWarning,
  needsAttention,
  type AgentStatus,
  type SpaceNode,
  type Terminal,
} from "./snapshot";

/**
 * The ids of the panes that are done with a warning (#1152). Only the agent's own tone: these ring
 * and are listed in the notification center, which a failed verify is not.
 */
export function warningIds(panes: ReadonlyMap<string, Terminal>): Set<string> {
  return new Set(
    [...panes]
      .filter(([, pane]) => isWarning(pane.agent_status, pane.agent_tone))
      .map(([id]) => id),
  );
}

/** What `Attention.observe` needs of the panes beside their statuses: warnings and stale ids. */
export function paneMarks(
  panes: ReadonlyMap<string, Terminal>,
): [warnings: Set<string>, stale: Set<string>] {
  const stale = [...panes].filter(([, pane]) => pane.stale).map(([id]) => id);
  return [warningIds(panes), new Set(stale)];
}

const same = (a: ReadonlySet<string>, b: ReadonlySet<string>) =>
  a.size === b.size && [...a].every((id) => b.has(id));

const sameTimes = (a: ReadonlyMap<string, number>, b: ReadonlyMap<string, number>) =>
  a.size === b.size && [...a].every(([id, t]) => b.get(id) === t);

/** A pane whose agent turned blocked, failed or finished since the previous snapshot. */
export interface StatusChange {
  paneId: string;
  status: "blocked" | "error" | "done";
}

/**
 * Unread and attention marks of agent panes. UI bookkeeping only (herdr owns pane state): a pane
 * that turns blocked while not viewed rings until viewed, one that finishes (done) while not
 * viewed counts as unread until viewed. A stale pane (its machine is not connected) keeps its last
 * known status and marks, so a connection break reports nothing again (#2660).
 */
@Injectable({ providedIn: "root" })
export class Attention {
  private previous: ReadonlyMap<string, AgentStatus> | null = null;
  private previousWarnings: ReadonlySet<string> = new Set();
  private previousViewed: ReadonlySet<string> = new Set();
  /** Panes the user marked unread; they stay marked while viewed (#725). */
  private readonly manual = new Set<string>();
  /** Panes that turned blocked while no tab showed them. */
  readonly attention = signal<ReadonlySet<string>>(new Set());
  /** Panes that finished while no tab showed them. */
  readonly unread = signal<ReadonlySet<string>>(new Set());
  /** Panes with a mark (ringing or unread): what the dock badge counts. */
  readonly count = computed(() => new Set([...this.attention(), ...this.unread()]).size);
  private readonly _changedAt = signal<ReadonlyMap<string, number>>(new Map());
  /**
   * When each pane's status last changed (epoch ms, in memory, #722). A pane first seen counts
   * from the snapshot that showed it, so after a restart every pane starts at the app start.
   */
  readonly changedAt = this._changedAt.asReadonly();
  /** The panes that turned blocked or done in the latest snapshot that had any (a new array each time). */
  readonly lastChanges = signal<readonly StatusChange[]>([]);

  /** Puts the unread mark back on a pane (not persisted); it follows the clear rules of `observe`. */
  markUnread(paneId: string): void {
    this.manual.add(paneId);
    if (this.unread().has(paneId)) return;
    this.unread.set(new Set([...this.unread(), paneId]));
  }

  /**
   * Folds a snapshot of pane statuses in; `viewed` are the panes whose tab is on screen. Returns
   * the panes that turned blocked or done (panes seen for the first time do not count). The status
   * of a `stale` pane is ignored; one never seen connected stays unseen.
   */
  observe(
    reported: ReadonlyMap<string, AgentStatus>,
    viewed: ReadonlySet<string>,
    now: number = Date.now(),
    warned: ReadonlySet<string> = new Set(),
    stale: ReadonlySet<string> = new Set(),
  ): StatusChange[] {
    const statuses = new Map(
      [...reported].map(([id, status]) => [
        id,
        stale.has(id) ? (this.previous?.get(id) ?? status) : status,
      ]),
    );
    const warnings = new Set([
      ...warned,
      ...[...this.previousWarnings].filter((id) => stale.has(id)),
    ]);
    const times = new Map(this._changedAt());
    for (const [id, status] of statuses) {
      if (!times.has(id) || (this.previous?.has(id) && this.previous.get(id) !== status))
        times.set(id, now);
    }
    for (const id of [...times.keys()]) if (!statuses.has(id)) times.delete(id);
    if (!sameTimes(times, this._changedAt())) this._changedAt.set(times);
    const changes: StatusChange[] = [];
    const attention = new Set(this.attention());
    const unread = new Set(this.unread());
    for (const [id, status] of statuses) {
      const before = this.previous?.get(id);
      // `done` with a warning (#1152) rings like a block.
      const warn = status === "done" && warnings.has(id);
      const wasWarn = this.previousWarnings.has(id);
      const urgent = needsAttention(status) || warn;
      if (
        before !== undefined &&
        (status !== before || (warn && !wasWarn)) &&
        (needsAttention(status) || status === "done")
      )
        changes.push({ paneId: id, status: status as StatusChange["status"] });
      if (this.manual.has(id) && (status === "working" || urgent)) {
        this.manual.delete(id);
        unread.delete(id);
      }
      if (viewed.has(id)) {
        attention.delete(id);
        // A manual mark survives while the pane stays viewed.
        if (this.manual.has(id) && this.previousViewed.has(id)) unread.add(id);
        else {
          this.manual.delete(id);
          unread.delete(id);
        }
      } else if (status !== before || warn !== wasWarn) {
        if (urgent) attention.add(id);
        else if (status === "done" && before !== undefined) unread.add(id);
      }
      if (!urgent) attention.delete(id);
    }
    for (const id of [...attention, ...unread]) {
      if (!statuses.has(id)) {
        attention.delete(id);
        unread.delete(id);
        this.manual.delete(id);
      }
    }
    this.previousViewed = new Set(viewed);
    this.previous = new Map(
      [...statuses].filter(([id]) => !stale.has(id) || this.previous?.has(id)),
    );
    this.previousWarnings = new Set([...warnings].filter((id) => statuses.get(id) === "done"));
    if (changes.length) this.lastChanges.set(changes);
    if (!same(attention, this.attention())) this.attention.set(attention);
    if (!same(unread, this.unread())) this.unread.set(unread);
    return changes;
  }
}

/** Unread panes of a workspace: what its row shows as the sum of its panes. */
export function workspaceUnread(space: SpaceNode, unread: ReadonlySet<string>): number {
  return space.rows.filter((row) => unread.has(row.pane.terminal_id)).length;
}

/** "Mark as unread" is offered for an agent that is done or idle and not unread already. */
export function canMarkUnread(
  pane: Terminal | undefined,
  unread: ReadonlySet<string>,
): pane is Terminal {
  return (
    !!pane &&
    agentKind(pane) !== undefined &&
    (pane.agent_status === "done" || pane.agent_status === "idle") &&
    !unread.has(pane.terminal_id)
  );
}
