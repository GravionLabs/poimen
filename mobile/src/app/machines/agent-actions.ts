import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  Input,
  OnDestroy,
  signal,
} from "@angular/core";
import { HxButton, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import { Bridge, CallError } from "../bridge";
import { AgentDrafts, Draft, Feedback } from "./agent-drafts";
import { Fleet } from "./fleet";
import { Agent, Question, Terminal } from "./machine-model";

/** The agent's status and open question: feedback about one is stale once it changed. */
const stateKey = (agent: Agent | undefined): string =>
  `${agent?.status ?? "none"}/${agent?.question?.id ?? ""}`;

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

/** A prompt whose call ended without the machine's answer may or may not have been typed. It is
 * never sent again by itself. */
const PROMPT_UNKNOWN: Record<string, string> = {
  connection_ended: "Not known whether the prompt was sent: the connection dropped.",
  timeout: "Not known whether the prompt was sent: the machine did not answer in time.",
};

const code = (error: unknown): string | undefined =>
  typeof error === "object" && error !== null && "code" in error
    ? String((error as CallError).code)
    : undefined;

/** What the phone may do for one agent: answer its question with one of the offered choices, or
 * prompt it while it is neither working nor blocked. The server guards both; the view only never
 * offers what the server would refuse anyway. A reconnect destroys the view, so the typed text
 * and the results live in `AgentDrafts`. */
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
export class AgentActions implements OnDestroy {
  private readonly bridge = inject(Bridge);
  private readonly fleet = inject(Fleet);
  private readonly drafts = inject(AgentDrafts);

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
  /** The question answered or refused as stale: the status event after an answer still carries
   * it, so it stays hidden until the list brings the next. */
  private readonly closedId = signal<string | null>(null);
  private readonly draft = computed<Draft>(() =>
    this.drafts.of(this.machine(), this.current()?.id ?? ""),
  );
  protected readonly busy = computed(() => this.draft().busy());
  protected readonly text = computed(() => this.draft().text());
  /** The last result: a success until the next action, a warning or an error while the agent's
   * state it is about holds. The result of a prompt also stays once the view went away, as the
   * agent may have moved on before the user could read it. */
  protected readonly feedback = computed(() => {
    const result = this.draft().result();
    if (!result) return null;
    if (result.severity === "success" || result.about === undefined) return result;
    if (result.prompt && this.draft().held()) return result;
    return result.about === stateKey(this.agent()) ? result : null;
  });

  /** The question the phone may answer: open, not known stale, and no permission request of a
   * machine that refused this device approvals on this connection. */
  protected readonly offered = computed<Question | null>(() => {
    const agent = this.agent();
    const question = agent?.status === "blocked" ? agent.question : undefined;
    if (!question || question.id === this.closedId()) return null;
    if (question.kind === "permission" && this.fleet.approvalsOff(this.machine())) return null;
    return question;
  });

  /** A prompt goes to an agent that neither works nor waits at a dialog. */
  protected readonly promptable = computed(() => {
    const status = this.agent()?.status;
    return status !== undefined && status !== "working" && status !== "blocked";
  });

  ngOnDestroy(): void {
    this.draft().held.set(true);
  }

  protected setText(event: Event): void {
    this.draft().text.set((event.target as HTMLInputElement).value);
  }

  async answer(question: Question, choice: string): Promise<void> {
    const terminal = this.current();
    // Only a choice the question offers is ever sent.
    if (!terminal || this.busy() || !question.choices.includes(choice)) return;
    const draft = this.draft();
    draft.busy.set(true);
    const show = this.reporter(draft, false);
    try {
      const result = await this.bridge.agentAnswer(
        this.machine(),
        terminal.id,
        question.id,
        choice,
      );
      if (result.answered) {
        this.closedId.set(question.id);
        show("success", `Answered: ${choice}`);
      } else {
        if (result.refused === "stale") this.closedId.set(question.id);
        const refused = result.refused ?? "";
        show("warn", ANSWER_REFUSED[refused] ?? refused);
      }
    } catch (error) {
      if (question.kind === "permission" && code(error) === "not_allowed") {
        this.fleet.refuseApprovals(this.machine());
      }
      show("error", reason(error));
    } finally {
      draft.busy.set(false);
    }
  }

  /** Clears the last result and shows the next one about the agent's state as it is now, when
   * the call starts: a change while it runs makes a warning or an error stale at once. A result
   * with `unbound` is about no state. */
  private reporter(
    draft: Draft,
    prompt: boolean,
  ): (severity: Feedback["severity"], text: string, unbound?: boolean) => void {
    draft.result.set(null);
    draft.held.set(false);
    const about = stateKey(this.agent());
    return (severity, text, unbound) =>
      draft.result.set({ severity, text, prompt, about: unbound ? undefined : about });
  }

  async send(event?: Event): Promise<void> {
    event?.preventDefault();
    const terminal = this.current();
    const text = this.text();
    if (!terminal || this.busy() || !this.promptable() || text.trim() === "") return;
    const draft = this.draft();
    draft.busy.set(true);
    const show = this.reporter(draft, true);
    try {
      const result = await this.bridge.agentPrompt(this.machine(), terminal.id, text);
      if (result.sent) {
        // What was typed while the call ran is the next draft.
        if (draft.text() === text) draft.text.set("");
        show("success", "Sent.");
      } else {
        const refused = result.refused ?? "";
        show("warn", PROMPT_REFUSED[refused] ?? refused);
      }
    } catch (error) {
      const unknown = PROMPT_UNKNOWN[code(error) ?? ""];
      // Else the server's reason verbatim: a command, control characters, an empty prompt.
      if (unknown) show("warn", unknown, true);
      else show("error", reason(error));
    } finally {
      draft.busy.set(false);
    }
  }
}
