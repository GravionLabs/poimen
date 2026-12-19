import { ChangeDetectionStrategy, Component, computed, inject, Input, signal } from "@angular/core";
import { HxButton, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import { Bridge, CallError } from "../bridge";
import { Fleet } from "./fleet";
import { Agent, Question, Terminal } from "./machine-model";

type Feedback = { severity: "success" | "warn" | "error"; text: string };

/** Why the server took no prompt (`PromptRefusal`), in words. */
const PROMPT_REFUSED: Record<string, string> = {
  working: "The agent is working on a turn; nothing was sent.",
  blocked: "The agent waits at a dialog; nothing was sent.",
  draft: "The input box on the machine holds unsent text; nothing was sent.",
  no_agent: "No agent runs in this terminal anymore; nothing was sent.",
};

/** Why the server took no answer (`AnswerRefusal`), in words. */
const ANSWER_REFUSED: Record<string, string> = {
  stale: "This question was answered elsewhere or is no longer open. Refreshing…",
  draft: "Input reached the terminal after the question; answer it on the machine.",
  no_agent: "No agent runs in this terminal anymore.",
};

/** The message of a rejected call: the machine's or the core's, verbatim. */
function reason(error: unknown): string {
  if (typeof error === "object" && error !== null && "message" in error) {
    return String((error as CallError).message);
  }
  return String(error);
}

const code = (error: unknown): string | undefined =>
  typeof error === "object" && error !== null && "code" in error
    ? String((error as CallError).code)
    : undefined;

/** What the phone may do for one agent: answer its question with one of the offered choices, or
 * prompt it while it is neither working nor blocked. The server guards both; the view only never
 * offers what the server would refuse anyway. */
@Component({
  selector: "app-agent-actions",
  imports: [HxButton, HxInput, HxMessage],
  templateUrl: "./agent-actions.html",
  styles: `
    .actions {
      display: flex;
      flex-direction: column;
      gap: var(--h-space-2);
    }

    .question-text,
    .waits {
      margin: 0;
      font-size: var(--h-font-size-sm);
      overflow-wrap: anywhere;
    }

    .waits {
      color: var(--h-text-muted-color);
    }

    .choices,
    .prompt {
      display: flex;
      flex-wrap: wrap;
      gap: var(--h-space-2);
    }

    .prompt-text {
      flex: 1;
      min-width: 0;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AgentActions {
  private readonly bridge = inject(Bridge);
  private readonly fleet = inject(Fleet);

  /** Decorator inputs (set into signals): the specs run without the signal-input transform. */
  private readonly machine = signal("");
  @Input({ required: true }) set machineId(machineId: string) {
    this.machine.set(machineId);
  }
  private readonly current = signal<Terminal | null>(null);
  @Input({ required: true }) set terminal(terminal: Terminal) {
    this.current.set(terminal);
  }

  protected readonly agent = computed<Agent | undefined>(() => this.current()?.agent);
  /** The question whose answer was refused as stale, hidden until the list brings the next. */
  private readonly staleId = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly feedback = signal<Feedback | null>(null);
  protected readonly text = signal("");

  /** The question the phone may answer: open, not known stale, and no permission request of a
   * machine that refused this device approvals on this connection. */
  protected readonly offered = computed<Question | null>(() => {
    const agent = this.agent();
    const question = agent?.status === "blocked" ? agent.question : undefined;
    if (!question || question.id === this.staleId()) return null;
    if (question.kind === "permission" && this.fleet.approvalsOff(this.machine())) return null;
    return question;
  });

  /** A prompt goes to an agent that neither works nor waits at a dialog. */
  protected readonly promptable = computed(() => {
    const status = this.agent()?.status;
    return status !== undefined && status !== "working" && status !== "blocked";
  });

  protected setText(event: Event): void {
    this.text.set((event.target as HTMLInputElement).value);
  }

  async answer(question: Question, choice: string): Promise<void> {
    const terminal = this.current();
    // Only a choice the question offers is ever sent.
    if (!terminal || this.busy() || !question.choices.includes(choice)) return;
    this.busy.set(true);
    this.feedback.set(null);
    try {
      const result = await this.bridge.agentAnswer(
        this.machine(),
        terminal.id,
        question.id,
        choice,
      );
      if (result.answered) {
        this.feedback.set({ severity: "success", text: `Answered: ${choice}` });
      } else {
        if (result.refused === "stale") this.staleId.set(question.id);
        const refused = result.refused ?? "";
        this.feedback.set({ severity: "warn", text: ANSWER_REFUSED[refused] ?? refused });
      }
    } catch (error) {
      if (question.kind === "permission" && code(error) === "not_allowed") {
        this.fleet.refuseApprovals(this.machine());
      }
      this.feedback.set({ severity: "error", text: reason(error) });
    } finally {
      this.busy.set(false);
    }
  }

  async send(event?: Event): Promise<void> {
    event?.preventDefault();
    const terminal = this.current();
    const text = this.text();
    if (!terminal || this.busy() || !this.promptable() || text.trim() === "") return;
    this.busy.set(true);
    this.feedback.set(null);
    try {
      const result = await this.bridge.agentPrompt(this.machine(), terminal.id, text);
      if (result.sent) {
        this.text.set("");
        this.feedback.set({ severity: "success", text: "Sent." });
      } else {
        const refused = result.refused ?? "";
        this.feedback.set({ severity: "warn", text: PROMPT_REFUSED[refused] ?? refused });
      }
    } catch (error) {
      // The server's reason verbatim: a command, control characters, an empty prompt.
      this.feedback.set({ severity: "error", text: reason(error) });
    } finally {
      this.busy.set(false);
    }
  }
}
