import { Service, inject, signal } from "@angular/core";
import { AgentPrompts } from "./agent-prompt";

/**
 * The unsent text of the prompt bars, by terminal. It outlives the bars, so a tab switch loses
 * nothing, and it lives for the app session.
 */
@Service()
export class PromptDrafts {
  private readonly prompts = inject(AgentPrompts);
  private readonly texts = signal<ReadonlyMap<string, string>>(new Map());
  private readonly inFlight = signal<ReadonlySet<string>>(new Set());

  text(terminalId: string): string {
    return this.texts().get(terminalId) ?? "";
  }

  /** `""` forgets the draft. */
  set(terminalId: string, text: string): void {
    const held = this.text(terminalId).trim() !== "";
    this.texts.update((all) => {
      const next = new Map(all);
      if (text) next.set(terminalId, text);
      else next.delete(terminalId);
      return next;
    });
    // Text in a bar is not input to the terminal, so the server is told, or it would hibernate
    // the agent under it.
    const holds = text.trim() !== "";
    if (holds !== held) void this.prompts.draft(terminalId, holds);
  }

  /** Whether a prompt to the terminal is on its way: a bar made meanwhile must not send it again. */
  sending(terminalId: string): boolean {
    return this.inFlight().has(terminalId);
  }

  setSending(terminalId: string, sending: boolean): void {
    this.inFlight.update((all) => {
      const next = new Set(all);
      if (sending) next.add(terminalId);
      else next.delete(terminalId);
      return next;
    });
  }
}
