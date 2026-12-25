// The state word of an agent, with what OSC 7501 adds.
import { plainText } from "./plain-text";
import type { SessionLink } from "./session-link";
import { isWarning, validProgress, type AgentStatus, type Terminal } from "./snapshot";
import { verifyPhrase } from "./verify-state";

/** What a status label adds to the plain state (#682). */
export interface StateDetails {
  kind?: string;
  progress?: number;
  tone?: string;
  verify?: SessionLink["verify"];
}

/** The details of a pane, for {@link stateText}. */
export function paneDetails(
  pane: Pick<Terminal, "agent_kind" | "agent_progress" | "agent_tone" | "verify">,
): StateDetails {
  return {
    kind: pane.agent_kind,
    progress: pane.agent_progress,
    tone: pane.agent_tone,
    verify: pane.verify,
  };
}

/**
 * The state word with what OSC 7501 adds: `waiting: permission` for a block of a known kind,
 * `working 40%` with progress, `done, verify passed` for a verified `done`, else the status itself;
 * `undefined` for `unknown`.
 */
export function stateText(status: AgentStatus, details: StateDetails = {}): string | undefined {
  if (status === "unknown") return undefined;
  const kind = plainText(details.kind);
  const progress = validProgress(details.progress);
  let text: string = status;
  if (status === "blocked" && kind) text = `waiting: ${kind}`;
  if (isWarning(status, details.tone)) text = "done: warning";
  if (progress !== undefined && status !== "done" && status !== "idle") text += ` ${progress}%`;
  const verify = status === "done" ? verifyPhrase(details.verify) : undefined;
  return verify ? `${text}, ${verify}` : text;
}
