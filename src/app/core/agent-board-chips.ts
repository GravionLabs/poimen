/** The chips of the agent board (#1372): the chosen spaces, repositories and machines. */
export interface AgentBoardChips {
  spaces: string[];
  repos: string[];
  machines: string[];
}

export const NO_CHIPS: AgentBoardChips = {
  spaces: [],
  repos: [],
  machines: [],
};

/** The chips as stored: only text values, no duplicates; undefined when none is chosen. */
export function cleanChips(raw: unknown): AgentBoardChips | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const group = (v: unknown): string[] =>
    Array.isArray(v)
      ? [...new Set(v.filter((x): x is string => typeof x === "string" && x !== ""))]
      : [];
  const r = raw as Record<string, unknown>;
  const chips = {
    spaces: group(r["spaces"]),
    repos: group(r["repos"]),
    machines: group(r["machines"]),
  };
  return chips.spaces.length + chips.repos.length + chips.machines.length ? chips : undefined;
}
