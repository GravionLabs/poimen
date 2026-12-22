// `agent_answer` of the demo backend: like the server, it takes one of the choices of the open question,
// once, and the agent then works on.
import type { Snapshot } from "../../app/core/snapshot";
import type { Answer } from "../kit/backend";

export const answerAgent: Answer = async (args, backend) => {
  const snapshot = await backend.invoke<Snapshot>("snapshot");
  const pane = snapshot.terminals.find((t) => t.terminal_id === args?.["target"]);
  const question = pane?.agent_question;
  if (!pane || question?.id !== args?.["questionId"]) return { answered: false, refused: "stale" };
  if (!question?.choices.includes(String(args?.["choice"]))) {
    throw new Error("not a choice of the question");
  }
  const { agent_question: _question, agent_kind: _kind, agent_message: _text, ...rest } = pane;
  const working = { ...rest, agent_status: "working" as const, agent_status_since: Date.now() };
  backend.set("snapshot", {
    ...snapshot,
    terminals: snapshot.terminals.map((t) => (t === pane ? working : t)),
  });
  backend.emit("backend", {
    kind: "terminal.agent_status_changed",
    data: { terminal_id: pane.terminal_id, agent_status: "working" },
  });
  return { answered: true };
};
