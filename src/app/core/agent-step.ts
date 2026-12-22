import type { Terminal } from "./snapshot";

/** The step of an agent: the `step` token, else its older name `deliver_step`. */
export function agentStep(tokens: Terminal["tokens"]): string | undefined {
  return tokens?.["step"]?.trim() || tokens?.["deliver_step"]?.trim() || undefined;
}

/** What `$name` shows in a row layout: `$step` and `$deliver_step` both show the step. */
export function namedToken(tokens: Terminal["tokens"], name: string): string | undefined {
  return name === "step" || name === "deliver_step" ? agentStep(tokens) : tokens?.[name]?.trim();
}
