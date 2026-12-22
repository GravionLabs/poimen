import type { Terminal } from "../core/snapshot";
import type { TrustRequest } from "../core/space-actions";
import type { Runner } from "../core/runner-settings";
import { runState, startedAt, type DeliverCard } from "./deliver-status";

/** What a runner works on (the wire shape of `Target` in `deliver_start.rs`). */
export type DeliverTarget =
  | { kind: "milestone"; name: string }
  | { kind: "issues"; numbers: number[] };

/** The values of the dialog (the wire shape of `Request` in `deliver_start.rs`). */
export interface DeliverRequest {
  /** The name of the runner; `null` asks for a plan without one (agent with prompt). */
  runner: string | null;
  target: DeliverTarget;
  /** Adds the runner's `watchArgs`. */
  watch?: boolean;
}

/** What `deliver_plan` answers. */
export interface DeliverPlan {
  available: boolean;
  base: string | null;
  command: string;
  error: string | null;
  tab: string;
}

/** What `deliver_start` answers (`Outcome` of `deliver_start.rs`). */
export type DeliverOutcome =
  | { kind: "started"; terminal_id: string }
  | { kind: "ask"; request: TrustRequest }
  | { kind: "declined" }
  | { kind: "missing" };

/** What the user reads when the program of `runner` is not installed. */
export function missingText(runner: Pick<Runner, "command" | "missingHint">): string {
  const missing = `${runner.command[0]} is not installed or not on the PATH.`;
  return runner.missingHint ? `${missing} ${runner.missingHint}` : missing;
}

/** Why `target` cannot start a runner, else null. */
export function targetError(target: DeliverTarget): string | null {
  if (target.kind === "milestone") {
    if (!target.name.trim()) return "Pick a milestone.";
    return /\p{Cc}/u.test(target.name) ? "The milestone title has a control character." : null;
  }
  const ok =
    target.numbers.length > 0 && target.numbers.every((n) => Number.isSafeInteger(n) && n > 0);
  return ok ? null : "Issue numbers are positive whole numbers.";
}

/** "M016" or "#12, #15". */
export function targetText(target: DeliverTarget): string {
  return target.kind === "milestone" ? target.name : target.numbers.map((n) => `#${n}`).join(", ");
}

/** The request of the dialog, else null while the target cannot start; `watch` only when on. */
export function requestOf(
  target: DeliverTarget,
  form: { runner: string | null; watch: boolean },
): DeliverRequest | null {
  if (targetError(target)) return null;
  return { runner: form.runner, target, ...(form.watch ? { watch: true } : {}) };
}

/** A start by this action whose terminal may not have written its run file yet. */
export interface Launched {
  terminalId: string;
  /** `Date.now()` of the start. */
  at: number;
}

/** What stands in the way of a second loop for a repository. */
export type ActiveLoop = { kind: "running" } | { kind: "pending"; terminalId: string };

/**
 * The loop of the repository at `root` on this Mac that a second start must not duplicate: a
 * running, not stale run, else a start by this action whose terminal still exists and whose run
 * file has not appeared yet (no run of the repository started since). `undefined` when none.
 */
export function activeLoop(
  cards: readonly DeliverCard[],
  launched: Launched | undefined,
  terminals: readonly Pick<Terminal, "terminal_id">[],
  root: string,
  now: number,
): ActiveLoop | undefined {
  const mine = cards.filter((c) => c.root === root && c.machine === undefined);
  const running = mine.some(
    (c) => c.state.kind === "ok" && runState(c.state.status, now) === "running",
  );
  if (running) return { kind: "running" };
  if (!launched || !terminals.some((t) => t.terminal_id === launched.terminalId)) return undefined;
  const appeared = mine.some((c) => {
    if (c.state.kind !== "ok") return false;
    const start = Date.parse(startedAt(c.state.status) ?? c.state.status.updated);
    // Allows a few seconds of clock skew between the app and the loop.
    return Number.isFinite(start) && start >= launched.at - 5_000;
  });
  return appeared ? undefined : { kind: "pending", terminalId: launched.terminalId };
}

/** The refusal text of a second start. */
export function activeText(active: ActiveLoop): string {
  return active.kind === "running"
    ? "A loop is already running for this repository."
    : "A loop was just started for this repository; its run has not appeared yet.";
}
