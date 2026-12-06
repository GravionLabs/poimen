import { ChangeDetectionStrategy, Component, Input, inject, signal } from "@angular/core";
import { HxButton, HxField, HxInput } from "@gravionlabs/helix-ui";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import type { Attention, GroupRun } from "./deliver-status";
import { RunCommands, controlsOf, outcomeLabel, outcomeOf } from "./run-commands";

/**
 * The controls of a run that takes commands (#747): "Stop after this task" and, behind a
 * confirmation, "Stop now"; with `attention` the answer field of an open attention. Shown only
 * for the command types in the run's `accepts`; the outcome comes from the run's events.
 */
@Component({
  selector: "app-run-controls",
  imports: [DialogShell, HxButton, HxField, HxInput],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./run-controls.html",
  styles: `
    :host {
      display: block;
    }
    .row {
      display: flex;
      flex-wrap: wrap;
      gap: var(--h-space-2);
      align-items: center;
    }
    .outcome {
      margin: var(--h-space-1) 0 0;
    }
    .rejected,
    .failed {
      color: var(--h-color-danger, inherit);
    }
  `,
})
export class RunControls {
  private readonly commands = inject(RunCommands);
  @Input({ required: true }) run!: GroupRun;
  /** Set: the answer field of this attention; unset: the stop controls of the run. */
  @Input() attention: Attention | null = null;

  protected readonly confirming = signal(false);
  protected readonly text = signal("");
  protected readonly choice = signal("");

  protected controls() {
    return controlsOf(this.run.card, this.run.status);
  }

  private control(): string {
    return this.attention ? `answer:${this.attention.id}` : "stop";
  }

  /** The outcome of the latest command of this control, from the run's events. */
  protected shown(): { state: string; text: string } | null {
    const sent = this.commands.latest(this.run.card.run, this.control());
    if (!sent) return null;
    const outcome = outcomeOf(sent, this.run.status.commands);
    return { state: outcome.state, text: outcomeLabel(sent, outcome) };
  }

  protected stop(when: "after-task" | "now"): void {
    this.confirming.set(false);
    void this.commands.send(
      this.run.card,
      { type: "run.stop", when },
      when === "now" ? "Stop now" : "Stop after this task",
      "stop",
    );
  }

  protected setText(event: Event): void {
    this.text.set((event.target as HTMLInputElement).value);
  }

  protected pick(choice: string): void {
    this.choice.set(choice);
    this.text.set(choice);
  }

  protected answer(): void {
    const a = this.attention;
    const text = this.text().trim();
    if (!a || !text) return;
    const choice = this.choice();
    void this.commands.send(
      this.run.card,
      {
        type: "attention.answer",
        attention: a.id,
        text,
        ...(choice && a.choices?.includes(choice) ? { choice } : {}),
      },
      "Answer",
      this.control(),
    );
    this.text.set("");
    this.choice.set("");
  }
}
