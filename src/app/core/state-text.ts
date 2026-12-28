// The state word of an agent, with what OSC 7501 adds.
import { plainText } from "./plain-text";
import type { SessionLink } from "./session-link";
import type { AgentStatus, Terminal } from "./snapshot";
import { verifyPhrase } from "./verify-state";

/** The only tone OSC 7501 knows (#1152): a `done` that wants a look. */
export const WARNING_TONE = "warning";

/** Whether a status and tone are a finished agent with a warning; the tone means nothing for another status. */
export function isWarning(status: AgentStatus, tone: string | undefined): boolean {
  return status === "done" && tone === WARNING_TONE;
}

/** 0 to 100 as the backend reports it; anything else is no progress. */
export function validProgress(value: number | undefined): number | undefined {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 100
    ? value
    : undefined;
}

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
