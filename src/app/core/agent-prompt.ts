import { Injectable, inject, signal } from "@angular/core";
import { Machines } from "./machines";
import { TauriBridge } from "./tauri";

/** What happened to a prompt (wire type of the `agent_prompt` command; shapes live in `agent_session.rs`). */
export type PromptOutcome =
  | { kind: "started"; status: string }
  | { kind: "stalled" }
  | { kind: "timeout" }
  | { kind: "blocked" }
  | { kind: "failed"; message: string };

/** The line shown to the user for an outcome. */
export function promptMessage(outcome: PromptOutcome): string {
  switch (outcome.kind) {
    case "started":
      return outcome.status === "blocked"
        ? "Sent. The agent now waits for an answer."
        : "Sent. The agent is working.";
    case "stalled":
      return "Sent, but the agent showed no activity (stalled).";
    case "timeout":
      return "Timed out waiting for the agent to react.";
    case "blocked":
      return "The agent waits at an approval or question; nothing was sent.";
    case "failed":
      return outcome.message;
  }
}

/** Whether the prompt did what the user wanted. */
export function promptSucceeded(outcome: PromptOutcome): boolean {
  return outcome.kind === "started";
}

/**
 * Sends prompts to agents through the backend. It needs no controller and no focus, so
 * it works from a read-only tab. the backend owns the agent's state; nothing is stored here.
 */
@Injectable({ providedIn: "root" })
export class AgentPrompts {
  private readonly bridge = inject(TauriBridge);
  private readonly machines = inject(Machines, { optional: true });
  private readonly _drafts = signal<ReadonlySet<string>>(new Set());

  /** The panes whose prompt bar holds unsent text; a server restart would drop their draft guard (#1293). */
  readonly drafts = this._drafts.asReadonly();

  /** Submits `text` to the agent in pane `target`; a transport failure becomes a `failed` outcome. */
  async send(target: string, text: string): Promise<PromptOutcome> {
    // An agent of an offline machine is never prompted through another backend (#693).
    const blocked = this.machines?.blockedReason(target) ?? null;
    if (blocked) return { kind: "failed", message: blocked };
    try {
      return await this.bridge.invoke<PromptOutcome>("agent_prompt", {
        target,
        text,
      });
    } catch (err) {
      return { kind: "failed", message: String(err) };
    }
  }

  /**
   * Tells the backend that the prompt bar of `target` holds unsent text (or no longer does), so the
   * server does not hibernate its agent (#1163). A failure (an older server) is ignored: the draft
   * is only a guard.
   */
  async draft(target: string, draft: boolean): Promise<void> {
    this._drafts.update((all) => {
      const next = new Set(all);
      if (draft) next.add(target);
      else next.delete(target);
      return next;
    });
    try {
      await this.bridge.invoke("terminal_draft", { target, draft });
    } catch {
      // Nothing to undo.
    }
  }
}
