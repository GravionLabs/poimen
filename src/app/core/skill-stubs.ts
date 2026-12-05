import { Injectable, computed, inject, signal } from "@angular/core";
import { TauriBridge } from "./tauri";

/**
 * The skill stubs of `poimen skills install` (#1345), over `skill_stubs_plan` and
 * `skill_stubs_install` of `src-tauri/src/skill_stubs.rs`: one `SKILL.md` per guide in the skill
 * directory of every agent that is set up. The backend writes only new files and files that still
 * have the hash it recorded; a file the user changed is skipped with its reason.
 */

/** What happens to one file (`Action` of `poimen_core::skill_stubs`). */
export type StubAction = "write" | "update" | "unchanged" | "remove" | "missing" | "skip";

export interface StubFile {
  path: string;
  action: StubAction;
  /** Why a file is skipped. */
  reason?: string;
}

/** One agent's skill directory and its files. */
export interface AgentStubs {
  agent: string;
  dir: string;
  files: StubFile[];
}

const ACTIONS: readonly StubAction[] = [
  "write",
  "update",
  "unchanged",
  "remove",
  "missing",
  "skip",
];

/** The answer of `skill_stubs_plan` or `skill_stubs_install`; malformed entries are skipped. */
export function parseAgentStubs(raw: unknown): AgentStubs[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((item): AgentStubs[] => {
    const r = (typeof item === "object" && item !== null ? item : {}) as Record<string, unknown>;
    if (typeof r["agent"] !== "string" || typeof r["dir"] !== "string") return [];
    const files = (Array.isArray(r["files"]) ? r["files"] : []).flatMap((f): StubFile[] => {
      const o = (typeof f === "object" && f !== null ? f : {}) as Record<string, unknown>;
      const action = o["action"] as StubAction;
      if (typeof o["path"] !== "string" || !ACTIONS.includes(action)) return [];
      const file: StubFile = { path: o["path"], action };
      if (typeof o["reason"] === "string") file.reason = o["reason"];
      return [file];
    });
    return [{ agent: r["agent"], dir: r["dir"], files }];
  });
}

/** The label of an action in the file list. */
export function actionLabel(file: StubFile): string {
  switch (file.action) {
    case "write":
      return "New";
    case "update":
      return "Update";
    case "unchanged":
      return "Up to date";
    case "skip":
      return "Kept";
    default:
      return file.action;
  }
}

/** Whether an install would write anything. */
export function hasWork(plan: readonly AgentStubs[]): boolean {
  return plan.some((a) => a.files.some((f) => f.action === "write" || f.action === "update"));
}

/** The outcome of an install as one sentence. */
export function installSummary(done: readonly AgentStubs[]): string {
  const files = done.flatMap((a) => a.files);
  const count = (action: StubAction) => files.filter((f) => f.action === action).length;
  const written = count("write") + count("update");
  const kept = count("skip");
  const parts = [`Skills installed: ${written} ${written === 1 ? "file" : "files"} written`];
  if (kept) parts.push(`${kept} changed ${kept === 1 ? "file" : "files"} kept`);
  return parts.join(", ");
}

@Injectable({ providedIn: "root" })
export class SkillStubs {
  private readonly bridge = inject(TauriBridge);
  private readonly _plan = signal<AgentStubs[] | null>(null);
  private readonly _busy = signal(false);
  private readonly _error = signal<string | null>(null);
  private readonly _message = signal<string | null>(null);
  /** What an install would do per agent; `null` until loaded. */
  readonly plan = this._plan.asReadonly();
  readonly busy = this._busy.asReadonly();
  readonly error = this._error.asReadonly();
  /** The outcome of the last install. */
  readonly message = this._message.asReadonly();
  /** Nothing to write: every file is up to date or kept, or no agent is set up. */
  readonly upToDate = computed(() => !hasWork(this._plan() ?? []));

  /** Reads what an install would write; writes nothing. */
  async load(): Promise<void> {
    this._message.set(null);
    await this.run(async () => {
      this._plan.set(parseAgentStubs(await this.bridge.invoke<unknown>("skill_stubs_plan")));
    });
  }

  /** Installs or updates the stubs, then shows the new plan. */
  async install(): Promise<void> {
    await this.run(async () => {
      const done = parseAgentStubs(await this.bridge.invoke<unknown>("skill_stubs_install"));
      this._message.set(installSummary(done));
      this._plan.set(parseAgentStubs(await this.bridge.invoke<unknown>("skill_stubs_plan")));
    });
  }

  private async run(step: () => Promise<void>): Promise<void> {
    this._busy.set(true);
    this._error.set(null);
    try {
      await step();
    } catch (e) {
      this._error.set(String(e));
    } finally {
      this._busy.set(false);
    }
  }
}
