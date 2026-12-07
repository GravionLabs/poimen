import { Injectable, computed, inject, signal } from "@angular/core";
import { TauriBridge } from "./tauri";

/** One agent a user action is about to start. */
export interface AgentStart {
  /** The program or agent kind that runs, as `agent_start` gets it. */
  program: string;
  /** Its arguments: opencode's account is the provider of the model they name (#1847). */
  args?: readonly string[];
  /** The shell line that runs, when it is not split into program and arguments. */
  command?: string;
  /** The chosen account; the default one without. */
  account?: string | null;
  /** The machine it starts on; this computer without. */
  machine?: string;
}

/** The open question: why the accounts are at their start threshold. */
export interface StartGateQuestion {
  /** "Claude 5h at 86 %, resets 09:50", one per account. */
  reasons: string[];
  answer(start: boolean): void;
}

/** The first word of a command line, without its quotes. */
export function programOf(command: string): string {
  const match = /^\s*(?:'([^']*)'|"([^"]*)"|(\S+))/.exec(command);
  return match?.[1] ?? match?.[2] ?? match?.[3] ?? "";
}

/** Drops the arguments the gate does not read, so that equal questions are asked once. */
function asked(start: AgentStart): AgentStart {
  if (/(^|[\\/])opencode(\.\w+)?$/i.test(start.program)) return start;
  return { program: start.program, account: start.account, machine: start.machine };
}

/**
 * The start gate of the app's agent starts (ADR 0033 stage 1, #1804): at the start threshold of an
 * account a start the user asks for needs a confirmation. The gate itself is
 * `poimen_core::limit_gate` behind `limits_start_gate`; a failing call counts as no reading.
 */
@Injectable({ providedIn: "root" })
export class StartGate {
  private readonly bridge = inject(TauriBridge);

  private readonly queue = signal<readonly StartGateQuestion[]>([]);
  /** The question on screen: the oldest open one. */
  readonly current = computed(() => this.queue()[0] ?? null);

  /**
   * Whether the user action that starts `starts` goes on: at once when no account is at its
   * threshold, else after one question for all of them.
   */
  async confirm(starts: readonly AgentStart[]): Promise<boolean> {
    const unique = new Map(starts.map(asked).map((s) => [JSON.stringify(s), s]));
    const answers = await Promise.all([...unique.values()].map((s) => this.reason(s)));
    const reasons = [...new Set(answers.filter((r): r is string => !!r))];
    if (reasons.length === 0) return true;
    return new Promise<boolean>((resolve) => {
      const question: StartGateQuestion = {
        reasons,
        answer: (start) => {
          this.queue.update((q) => q.filter((other) => other !== question));
          resolve(start);
        },
      };
      this.queue.update((q) => [...q, question]);
    });
  }

  private async reason(start: AgentStart): Promise<string | null> {
    try {
      return await this.bridge.invoke<string | null>("limits_start_gate", {
        program: start.program,
        args: start.args,
        command: start.command,
        account: start.account || null,
        machine: start.machine ?? null,
      });
    } catch {
      return null;
    }
  }
}
