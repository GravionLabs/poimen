/** An agent harness with its availability (`get_harnesses`, wire shape of `harness.rs`). */
export interface HarnessInfo {
  id: string;
  command: string[];
  models: string[];
  defaultModel: string | null;
  /** Text typed at the agent's prompt to end its session. */
  exitInput: string | null;
  /** Argv template appended to the command to resume a session (`{session}`); empty: none. */
  resumeArgs: string[];
  /** Argv template appended to the command for a headless one-shot call (`{prompt}`); empty: none. */
  printArgs: string[];
  /** The agent runs a skill typed as `/<skill>` (the palette Skills tab sends to such agents). */
  slashSkills: boolean;
  /** The program was found on the `PATH` of a child. */
  available: boolean;
}

/** The harnesses of a `get_harnesses` answer; malformed entries are skipped. */
export function parseHarnesses(raw: unknown): HarnessInfo[] {
  if (!Array.isArray(raw)) return [];
  const strings = (v: unknown): string[] =>
    Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  return raw.flatMap((item): HarnessInfo[] => {
    if (typeof item !== "object" || item === null) return [];
    const r = item as Record<string, unknown>;
    if (typeof r["id"] !== "string") return [];
    return [
      {
        id: r["id"],
        command: strings(r["command"]),
        models: strings(r["models"]),
        defaultModel: typeof r["defaultModel"] === "string" ? r["defaultModel"] : null,
        exitInput: typeof r["exitInput"] === "string" ? r["exitInput"] : null,
        resumeArgs: strings(r["resumeArgs"]),
        printArgs: strings(r["printArgs"]),
        slashSkills: r["slashSkills"] === true,
        available: r["available"] === true,
      },
    ];
  });
}
