import { NgTemplateOutlet } from "@angular/common";
import { ChangeDetectionStrategy, Component, Input, inject, signal } from "@angular/core";
import { FormControl, FormGroup, ReactiveFormsModule, Validators } from "@angular/forms";
import {
  HxButton,
  HxField,
  HxForm,
  HxInput,
  HxMessage,
  HxRadio,
  HxSelect,
} from "@gravionlabs/helix-ui";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { DeniedHosts } from "./denied-hosts";
import { cardKey, outcomeText, type Attention, type GroupRun } from "./deliver-status";
import { RunCommands, controlsOf, outcomeLabel, outcomeOf, type Sent } from "./run-commands";

/** What a control shows of a sent command: its state and sentence. */
interface Shown {
  key: string;
  state: string;
  text: string;
}

/**
 * The controls of a run that takes commands (#747): "Stop after this task" and, behind a
 * confirmation, "Stop now"; with `attention` the answer field of an open attention. Shown only
 * for the command types in the run's `accepts`, disabled with the reason while the machine of a
 * remote run cannot take a command (#1600); the outcome comes from the run's events and
 * stays after the control is gone (a stopped run, a resolved attention).
 */
@Component({
  selector: "app-run-controls",
  imports: [
    NgTemplateOutlet,
    DeniedHosts,
    DialogShell,
    HxButton,
    HxField,
    HxForm,
    HxInput,
    HxMessage,
    HxRadio,
    HxSelect,
    ReactiveFormsModule,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./run-controls.html",
  styles: `
    :host {
      display: block;
    }
    .answer {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-4);
    }
    .choice {
      display: flex;
      gap: var(--h-space-2);
      align-items: center;
    }
    .row {
      display: flex;
      flex-wrap: wrap;
      gap: var(--h-space-2);
      align-items: center;
    }
    .outcome {
      margin: var(--h-space-1) 0 0;
      font-size: var(--h-font-size-sm);
      color: var(--h-text-muted-color);
    }
  `,
})
export class RunControls {
  private readonly commands = inject(RunCommands);
  /**
   * The same run for the whole life of the controls: the parent keys them by `run.key`, so an open
   * confirmation or a typed answer never goes to another run. `@Input()` and not `input()`: the
   * specs compile with JIT and no signal-input transform.
   */
  @Input({ required: true }) run!: GroupRun;
  /** Set: the answer field of this attention; unset: the stop controls of the run. */
  @Input() attention: Attention | null = null;

  protected readonly confirming = signal(false);
  /** The answer: anything but blank. */
  protected readonly form = new FormGroup({
    text: new FormControl("", {
      nonNullable: true,
      validators: [Validators.required, Validators.pattern(/\S/)],
    }),
  });
  /** The picked choice; editing the text drops it: the command never carries a contradicting one. */
  protected readonly choice = signal("");
  /** A write is under way: the control stays off until it is done. */
  protected readonly sending = signal(false);

  protected controls() {
    return controlsOf(this.run.status);
  }

  /** Why the machine of the run takes no command now; `null` when it does. */
  protected blocked(): string | null {
    return this.commands.blockedReason(this.run.card);
  }

  private control(): string {
    const a = this.attention;
    return a ? `answer:${a.id}` : "stop";
  }

  private shownOf(sent: Sent | undefined): Shown | null {
    if (!sent) return null;
    const outcome = outcomeOf(sent, this.run.status.commands);
    return {
      key: sent.control,
      state: outcome.state,
      text: outcomeLabel(sent, outcome),
    };
  }

  /** The outcome of the latest command of this control, from the run's events. */
  protected shown(): Shown | null {
    return this.shownOf(this.commands.latest(this.run.card, this.control()));
  }

  /** The command did not get through: shown as an error, in the answer form above its button. */
  protected isError(s: Shown): boolean {
    return s.state === "rejected" || s.state === "failed";
  }

  /** No command now: one of this control is on its way or unanswered, or the machine takes none. */
  protected busy(): boolean {
    const s = this.shown();
    return this.sending() || s?.state === "pending" || this.blocked() !== null;
  }

  /**
   * The outcomes of answers whose attention is no longer open, shown on the run's own controls:
   * an applied answer resolves its attention, which takes the field away.
   */
  protected closedAnswers(): Shown[] {
    if (this.attention) return [];
    const run = this.run;
    const key = cardKey(run.card);
    const open = new Set(
      run.status.attentions.filter((a) => a.needsYou).map((a) => `answer:${a.id}`),
    );
    const controls = new Set(
      this.commands
        .sent()
        .filter((s) => s.run === key && s.control.startsWith("answer:"))
        .map((s) => s.control),
    );
    return [...controls]
      .filter((c) => !open.has(c))
      .flatMap((c) => this.shownOf(this.commands.latest(run.card, c)) ?? []);
  }

  protected async stop(when: "after-task" | "now"): Promise<void> {
    this.confirming.set(false);
    this.sending.set(true);
    try {
      await this.commands.send(
        this.run.card,
        { type: "run.stop", when },
        when === "now" ? "Stop now" : "Stop after this task",
        "stop",
      );
    } finally {
      this.sending.set(false);
    }
  }

  /** Picks a choice as the answer; "" unpicks it. */
  protected pick(choice: string): void {
    this.choice.set(choice);
    this.form.setValue({ text: choice });
  }

  protected async answer(hxForm: HxForm): Promise<void> {
    const a = this.attention;
    if (!a || this.busy()) return;
    if (this.form.invalid) {
      this.form.markAllAsTouched();
      return;
    }
    const text = this.form.getRawValue().text.trim();
    const choice = this.choice();
    let written = false;
    this.sending.set(true);
    try {
      written = await this.commands.send(
        this.run.card,
        {
          type: "attention.answer",
          attention: a.id,
          text,
          ...(choice && a.choices?.includes(choice) ? { choice } : {}),
        },
        `Answer to ${outcomeText(a) ?? a.id}`,
        this.control(),
      );
    } finally {
      this.sending.set(false);
    }
    // The text stays when the write failed, so the answer is not lost.
    if (written) {
      this.form.reset();
      hxForm.reset();
      this.choice.set("");
    }
  }
}
