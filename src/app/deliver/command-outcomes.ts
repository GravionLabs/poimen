// What the run state says of the run commands (`accepts`, `commands`): types and parsers.

/** The outcome of one command in the run state (`commands`), from its first `command.*` event. */
export interface CommandOutcome {
  command: string;
  status: "accepted" | "applied" | "rejected";
  reason: string | null;
  text: string | null;
}

const STATUSES: readonly string[] = ["accepted", "applied", "rejected"];

const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

export function parseAccepts(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((t): t is string => typeof t === "string" && t !== "") : [];
}

export function parseCommands(v: unknown): CommandOutcome[] {
  if (!Array.isArray(v)) return [];
  return v.flatMap((c) => {
    if (!isObject(c)) return [];
    const command = str(c["command"]);
    const status = c["status"];
    if (!command || typeof status !== "string" || !STATUSES.includes(status)) return [];
    return [
      {
        command,
        status: status as CommandOutcome["status"],
        reason: str(c["reason"]),
        text: str(c["text"]),
      },
    ];
  });
}
