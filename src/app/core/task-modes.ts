/** A task mode (`tasks.modes[]`, wire shape of `tasks.rs`). */
export interface TaskMode {
  name: string;
  worktree: boolean;
  /** Agent mode: the harness (`null`: the first of the registry), model and prompt template. */
  harness: string | null;
  model: string | null;
  prompt: string | null;
  /** An argv list, or a deprecated shell string; `null` for an agent mode. */
  command: string[] | string | null;
  branch: string;
  cleanup: string[] | string | null;
}

export interface TaskModes {
  modes: TaskMode[];
  worktreeDir: string;
}

export const DEFAULT_TASKS: TaskModes = {
  modes: [
    {
      name: "agent",
      worktree: true,
      harness: null,
      model: null,
      prompt: null,
      command: null,
      branch: "{type}/{nr}-{slug}",
      cleanup: null,
    },
  ],
  worktreeDir: ".worktrees",
};

function commandSpec(v: unknown): string[] | string | null {
  if (typeof v === "string") return v;
  if (Array.isArray(v) && v.every((x) => typeof x === "string")) return v as string[];
  return null;
}

/** The resolved task modes; the default when the shape is wrong. */
export function parseTaskModes(raw: unknown): TaskModes {
  if (typeof raw !== "object" || raw === null) return DEFAULT_TASKS;
  const r = raw as Record<string, unknown>;
  if (!Array.isArray(r["modes"]) || typeof r["worktreeDir"] !== "string") return DEFAULT_TASKS;
  const modes: TaskMode[] = [];
  for (const m of r["modes"]) {
    if (typeof m !== "object" || m === null) continue;
    const o = m as Record<string, unknown>;
    if (typeof o["name"] !== "string") continue;
    modes.push({
      name: o["name"],
      worktree: o["worktree"] !== false,
      harness: typeof o["harness"] === "string" ? o["harness"] : null,
      model: typeof o["model"] === "string" ? o["model"] : null,
      prompt: typeof o["prompt"] === "string" ? o["prompt"] : null,
      command: commandSpec(o["command"]),
      branch: typeof o["branch"] === "string" ? o["branch"] : DEFAULT_TASKS.modes[0].branch,
      cleanup: commandSpec(o["cleanup"]),
    });
  }
  return modes.length > 0 ? { modes, worktreeDir: r["worktreeDir"] } : DEFAULT_TASKS;
}
