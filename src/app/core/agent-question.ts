// The open question of a blocked agent (`agent_question` of the snapshot, the server's `AgentQuestion`)
// and what the agent board offers of it.
import { plainText } from "./plain-text";

export interface AgentQuestion {
  /** Given by the server; a new question gets a new one, and an answer names it. */
  id: string;
  /** `permission`: the choices are `allow once` and `deny`. */
  kind: "question" | "permission";
  text: string;
  choices: string[];
  /** When the server took the question, epoch ms. */
  asked_at?: number;
}

/** A terminal whose agent may wait on a question. */
export interface Asking {
  agent_question?: AgentQuestion;
}

/**
 * The question of a pane the user may answer with a click. An event changes the status before the next
 * snapshot changes the question, so only a `blocked` agent has one. Text that is not plain (a server
 * sends none) could show something else than what is answered: such a question is not offered.
 */
export function openQuestion(
  pane: Asking & { agent_status: string; ended?: boolean },
): AgentQuestion | undefined {
  const question = pane.agent_question;
  if (!question || pane.agent_status !== "blocked" || pane.ended) return undefined;
  if (question.kind !== "question" && question.kind !== "permission") return undefined;
  const texts = [question.text, ...question.choices];
  return texts.every((text) => text !== "" && plainText(text) === text) ? question : undefined;
}

/** The label of a choice: a permission's fixed choices in sentence case, else the agent's own label. */
export function choiceLabel(question: AgentQuestion, choice: string): string {
  return question.kind === "permission" ? choice[0].toUpperCase() + choice.slice(1) : choice;
}
