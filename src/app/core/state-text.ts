// The state word of an agent, with what OSC 7501 adds.
import { plainText } from "./plain-text";
import { isWarning, validProgress, type AgentStatus } from "./snapshot";

/** What a status label adds to the plain state (#682). */
export interface StateDetails {
  kind?: string;
  progress?: number;
  tone?: string;
}

/**
 * The state word with what OSC 7501 adds: `waiting: permission` for a block of a known kind,
 * `working 40%` with progress, else the status itself; `undefined` for `unknown`.
 */
export function stateText(status: AgentStatus, details: StateDetails = {}): string | undefined {
  if (status === "unknown") return undefined;
  const kind = plainText(details.kind);
  const progress = validProgress(details.progress);
  let text: string = status;
  if (status === "blocked" && kind) text = `waiting: ${kind}`;
  if (isWarning(status, details.tone)) text = "done: warning";
  if (progress !== undefined && status !== "done" && status !== "idle") text += ` ${progress}%`;
  return text;
}
