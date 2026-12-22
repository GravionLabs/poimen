import { ChangeDetectionStrategy, Component, computed, inject, input, signal } from "@angular/core";
import { HxButton, HxField, HxInput } from "@gravionlabs/helix-ui";
import { AgentPrompts, promptMessage, promptSucceeded } from "../core/agent-prompt";
import { PromptDrafts } from "../core/prompt-drafts";
import type { Terminal } from "../core/snapshot";

/** A one-line input that sends a prompt to the agent of a pane; works in a read-only tab. */
@Component({
  selector: "app-prompt-bar",
  imports: [HxButton, HxField, HxInput],
  templateUrl: "./prompt-bar.html",
  styleUrl: "./prompt-bar.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PromptBar {
  readonly pane = input.required<Terminal>();
  protected readonly text = computed(() => this.drafts.text(this.pane().terminal_id));
  protected readonly sending = computed(() => this.drafts.sending(this.pane().terminal_id));
  protected readonly result = signal<{ message: string; ok: boolean } | null>(null);
  private readonly prompts = inject(AgentPrompts);
  private readonly drafts = inject(PromptDrafts);

  protected type(event: Event): void {
    this.drafts.set(this.pane().terminal_id, (event.target as HTMLInputElement).value);
  }

  /** Sends the text; it is kept when the agent did not take it, so it can be retried. */
  async send(): Promise<void> {
    const id = this.pane().terminal_id;
    const text = this.text().trim();
    if (!text || this.sending()) return;
    this.drafts.setSending(id, true);
    this.result.set(null);
    const outcome = await this.prompts.send(id, text);
    this.drafts.setSending(id, false);
    this.result.set({ message: promptMessage(outcome), ok: promptSucceeded(outcome) });
    if (outcome.kind === "started" || outcome.kind === "stalled") this.drafts.set(id, "");
  }
}
