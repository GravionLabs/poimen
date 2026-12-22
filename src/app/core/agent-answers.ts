import { Injectable, inject, signal } from "@angular/core";
import type { AgentQuestion } from "./agent-question";
import { Machines } from "./machines";
import { splitId } from "./qualified-id";
import { RemoteSpaces } from "./remote-spaces";
import type { Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

/** What the `agent_answer` command answers (`AgentAnswerResult` of `poimen-protocol`). */
interface AnswerResult {
  answered: boolean;
  refused?: string;
}

/** What became of an answer, shown on the card. */
export interface AnswerNote {
  severity: "success" | "warn" | "error";
  text: string;
}

/** The answers of one pane. */
interface PaneAnswers {
  /** The choice that is on its way. */
  sending?: string;
  /** The question that is no longer open (answered or stale), hidden until the snapshot drops it. */
  closed?: string;
  note?: AnswerNote;
  /** The state of the agent the note was read with; missing until the snapshot was read again. */
  about?: string;
}

/** Why the server took no answer (`AnswerRefusal`); nothing was typed. */
const REFUSED: Record<string, string> = {
  stale: "That question is no longer open, so nothing was answered.",
  draft:
    "Something was typed into the terminal after the question, so nothing was answered. Open the card and answer there.",
  no_agent: "No agent runs in this terminal anymore, so nothing was answered.",
};

/** The error of a server that predates `agent.answer`. */
const UNKNOWN_METHOD = "unknown_method";

/** The agent's status, turn and question: a note is about one of these states. */
const stateOf = (pane: Terminal | undefined): string =>
  [pane?.agent_status, pane?.agent_status_since, pane?.agent_question?.id].join("/");

/**
 * Answers the open question of an agent from its card (`agent.answer`). The server decides whether
 * the question is still open and types the key; here is only what the card shows meanwhile. It lives
 * as long as the app, so a board that is closed and opened again cannot send an answer twice.
 */
@Injectable({ providedIn: "root" })
export class AgentAnswers {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly machines = inject(Machines, { optional: true });
  private readonly remote = inject(RemoteSpaces, { optional: true });
  private readonly panes = signal<ReadonlyMap<string, PaneAnswers>>(new Map());

  /** The choice on its way to the agent of a pane. */
  sending(paneId: string): string | undefined {
    return this.panes().get(paneId)?.sending;
  }

  /** Whether an answer of any pane is on its way. */
  busy(): boolean {
    return [...this.panes().values()].some((p) => p.sending !== undefined);
  }

  /** Whether the question was answered or refused as stale, also while the snapshot still has it. */
  closed(paneId: string, questionId: string): boolean {
    return this.panes().get(paneId)?.closed === questionId;
  }

  /** What became of the last answer, until the agent's state moves on from it. */
  note(paneId: string): AnswerNote | undefined {
    const { note, about } = this.panes().get(paneId) ?? {};
    const pane = this.pane(paneId);
    if (!note || (about !== undefined && about !== stateOf(pane))) return undefined;
    // An agent that goes on says enough.
    return note.severity === "success" && pane?.agent_status !== "blocked" ? undefined : note;
  }

  /** Sends one choice of `question`; nothing while an answer of the pane is on its way. */
  async answer(paneId: string, question: AgentQuestion, choice: string): Promise<void> {
    if (this.sending(paneId) !== undefined || this.closed(paneId, question.id)) return;
    this.panes.update((all) => new Map(all).set(paneId, { sending: choice }));
    const next = await this.send(paneId, question.id, choice);
    this.panes.update((all) => new Map(all).set(paneId, next));
    await this.refresh(paneId);
    const about = stateOf(this.pane(paneId));
    // A later answer of the pane has its own note.
    this.panes.update((all) =>
      all.get(paneId) === next ? new Map(all).set(paneId, { ...next, about }) : all,
    );
  }

  private async send(paneId: string, questionId: string, choice: string): Promise<PaneAnswers> {
    // An agent of an offline machine is never answered through another backend.
    const blocked = this.machines?.blockedReason(paneId) ?? null;
    if (blocked) {
      return { note: { severity: "error", text: `Nothing was answered: ${blocked}.` } };
    }
    try {
      const result = await this.bridge.invoke<AnswerResult>("agent_answer", {
        target: paneId,
        questionId,
        choice,
      });
      if (result.answered) {
        return { closed: questionId, note: { severity: "success", text: `Answered: ${choice}` } };
      }
      const refused = result.refused ?? "";
      const text = REFUSED[refused] ?? `Nothing was answered: ${refused || "the server refused"}.`;
      return {
        ...(refused === "stale" ? { closed: questionId } : {}),
        note: { severity: "warn", text },
      };
    } catch (err) {
      return { note: { severity: "error", text: this.failure(paneId, String(err)) } };
    }
  }

  private failure(paneId: string, reason: string): string {
    if (reason === UNKNOWN_METHOD) {
      const server = splitId(paneId).machine ?? "this computer";
      return `The server on ${server} is too old to take an answer here. Update it, or open the card and answer there.`;
    }
    // A lost connection does not tell whether the key was typed.
    return `The answer was not confirmed: ${reason}. Open the card to see what the agent shows.`;
  }

  private pane(paneId: string): Terminal | undefined {
    return this.store.all().terminals.find((t) => t.terminal_id === paneId);
  }

  /** Reads the snapshot of the server of the pane, so the card shows its current question. */
  private async refresh(paneId: string): Promise<void> {
    const { machine } = splitId(paneId);
    if (machine === undefined) await this.store.refresh();
    else await this.remote?.refresh(machine);
  }
}
