import { Injectable, signal } from "@angular/core";

/** A result to show. A warning or an error is stale once the agent's state it is about
 * (`about`) changed; one without it, like a success, stays until the next action. */
export type Feedback = {
  severity: "success" | "warn" | "error";
  text: string;
  about?: string;
  /** Of a prompt: it is shown after a reconnect whatever the agent does by then. */
  prompt?: boolean;
};

/** What the actions of one terminal hold while their view is gone: a reconnect destroys it. */
export class Draft {
  /** The typed, unsent prompt. */
  readonly text = signal("");
  /** An answer or a prompt is in flight. */
  readonly busy = signal(false);
  readonly result = signal<Feedback | null>(null);
  /** The view went away since the last action started. */
  readonly held = signal(false);
}

/** The drafts per machine and terminal, for as long as the terminal is listed. */
@Injectable({ providedIn: "root" })
export class AgentDrafts {
  private readonly byMachine = new Map<string, Map<string, Draft>>();

  of(machineId: string, terminalId: string): Draft {
    let drafts = this.byMachine.get(machineId);
    if (!drafts) this.byMachine.set(machineId, (drafts = new Map()));
    let draft = drafts.get(terminalId);
    if (!draft) drafts.set(terminalId, (draft = new Draft()));
    return draft;
  }

  /** Drops every draft of `machineId`: the machine was removed. */
  forget(machineId: string): void {
    this.byMachine.delete(machineId);
  }

  /** Drops the drafts of the terminals `machineId` no longer lists. */
  keep(machineId: string, terminalIds: readonly string[]): void {
    const drafts = this.byMachine.get(machineId);
    if (!drafts) return;
    const listed = new Set(terminalIds);
    for (const id of drafts.keys()) if (!listed.has(id)) drafts.delete(id);
  }
}
