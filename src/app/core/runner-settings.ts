/** What a runner can be started for. */
export type RunnerTarget = "issues" | "milestone";

/** One entry of `runners`: a program that works through issues or a milestone. */
export interface Runner {
  name: string;
  /** The program and its first arguments; shown only, the backend reads its own copy. */
  command: string[];
  targets: RunnerTarget[];
  /** The arguments that keep it watching; empty when it cannot. */
  watchArgs: string[];
  /** What to do when the program is missing. */
  missingHint: string | null;
}

const isTarget = (v: unknown): v is RunnerTarget => v === "issues" || v === "milestone";
const texts = (raw: unknown): string[] =>
  Array.isArray(raw) ? raw.filter((v): v is string => typeof v === "string") : [];

/** The runners of a backend payload; the backend has dropped the invalid entries. */
export function parseRunners(raw: unknown): Runner[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((entry: unknown) => {
    const r = (entry ?? {}) as Record<string, unknown>;
    const { name, missingHint } = r;
    const command = texts(r["command"]);
    if (typeof name !== "string" || !name || command.length === 0) return [];
    return [
      {
        name,
        command,
        targets: texts(r["targets"]).filter(isTarget),
        watchArgs: texts(r["watchArgs"]),
        missingHint: typeof missingHint === "string" ? missingHint : null,
      },
    ];
  });
}
