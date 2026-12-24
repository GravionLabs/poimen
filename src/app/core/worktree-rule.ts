import { Injectable, computed, inject, signal } from "@angular/core";
import type { BackendEvent } from "./backend";
import { TauriBridge } from "./tauri";

/** The first worktree start of an agent asks (`agent.worktree_rule_requested`, ADR 0026). */
export interface WorktreeRuleRequest {
  id: string;
  callerName: string;
  /** The directory of the repository of that start. */
  repository: string;
  /** The command line with its prompt, shown as is. */
  text: string;
  limit: number;
}

interface RuleData {
  id?: string;
  caller_name?: string;
  repository?: string;
  text?: string;
  limit?: number;
}

/** The event as a request; `null` when it lacks what the dialog shows. */
export function toRuleRequest(data: RuleData | null): WorktreeRuleRequest | null {
  if (!data?.id || !data.caller_name || !data.limit) return null;
  return {
    id: data.id,
    callerName: data.caller_name,
    repository: data.repository ?? "",
    text: data.text ?? "",
    limit: data.limit,
  };
}

/**
 * The question whether agents may start agents on new worktrees without asking (ADR 0026). The
 * server asks it once, saves the answer and holds the agent's call until then; one that times out
 * is settled by the server (`agent.worktree_rule_resolved`).
 */
@Injectable({ providedIn: "root" })
export class WorktreeRuleAsks {
  private readonly bridge = inject(TauriBridge);

  private readonly queue = signal<readonly WorktreeRuleRequest[]>([]);
  /** The question on screen: the oldest open one. */
  readonly current = computed(() => this.queue()[0] ?? null);
  readonly error = signal<string | null>(null);

  /** Applies one backend event; the ones that are not about the question are ignored. */
  handle(event: BackendEvent): void {
    const data = event.data as RuleData | null;
    switch (event.kind) {
      case "agent.worktree_rule_requested": {
        const request = toRuleRequest(data);
        if (request && !this.queue().some((r) => r.id === request.id)) {
          this.queue.update((q) => [...q, request]);
        }
        return;
      }
      case "agent.worktree_rule_resolved":
        this.queue.update((q) => q.filter((r) => r.id !== data?.id));
        return;
    }
  }

  /**
   * The user's answer for the question `id`, dropped when another one is on screen; `limit` goes
   * along with a yes.
   */
  async answer(id: string, allow: boolean, limit?: number): Promise<void> {
    const request = this.current();
    if (request?.id !== id) return;
    this.error.set(null);
    try {
      await this.bridge.invoke("agent_worktree_rule_answer", {
        id: request.id,
        allow,
        limit: allow ? limit : undefined,
      });
    } catch (e) {
      // Settled already (timed out): nothing is waiting for it anymore.
      this.error.set(typeof e === "string" ? e : String(e));
    }
    this.queue.update((q) => q.filter((r) => r.id !== request.id));
  }
}
