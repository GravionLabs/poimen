import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { parseMachineCheck, type MachineCheckItem } from "../core/machines";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";

/** The checks of `machine.check` the step shows; the hook checks belong to the integrations step. */
const TOOLS = [
  { id: "git", label: "git" },
  { id: "gh", label: "GitHub CLI (gh)" },
  { id: "gh_auth", label: "GitHub login (gh auth status)" },
  { id: "claude", label: "Claude Code" },
  { id: "copilot", label: "Copilot CLI" },
] as const;

export interface ToolRow {
  id: string;
  label: string;
  state: string;
  severity: "success" | "warn" | "secondary";
  detail: string | null;
  /** The command the user runs; poimen only shows it. */
  fix: string | null;
}

/** One row per tool; a check the server did not run (the login without `gh`) says so. */
export function toolRows(checks: readonly MachineCheckItem[]): ToolRow[] {
  return TOOLS.map(({ id, label }): ToolRow => {
    const check = checks.find((c) => c.id === id);
    if (!check) {
      return { id, label, state: "not checked", severity: "secondary", detail: null, fix: null };
    }
    const { state, severity } = stateOf(id, check.status);
    return {
      id,
      label,
      state,
      severity,
      detail: check.status === "ok" ? null : check.detail,
      fix: check.status === "ok" ? null : check.fix,
    };
  });
}

/** The state word of a check: a login is not signed in, a warning is optional, only a tool is missing. */
function stateOf(
  id: string,
  status: MachineCheckItem["status"],
): Pick<ToolRow, "state" | "severity"> {
  if (status === "ok") return { state: "✓ ok", severity: "success" };
  if (status === "warning") return { state: "! optional", severity: "secondary" };
  if (id === "gh_auth") return { state: "! not signed in", severity: "warn" };
  return { state: "✕ missing", severity: "warn" };
}

/** Setup step `tools`: what this computer has for tasks. Writes nothing. */
@Component({
  selector: "app-tools-step",
  imports: [HxButton, HxMessage, HxTag],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./tools-step.html",
  styleUrl: "./step.css",
})
export class ToolsStep {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);

  protected readonly rows = signal<ToolRow[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly running = signal(false);
  private latest = 0;

  constructor() {
    // Checks at once, and again when the local server becomes ready.
    const ready = computed(() => {
      const state = this.store.backend()?.state;
      return state === "running" || state === "started";
    });
    effect(() => {
      ready();
      untracked(() => void this.check());
    });
  }

  protected async check(): Promise<void> {
    const run = ++this.latest;
    this.running.set(true);
    let rows: ToolRow[] | null = null;
    let error: string | null = null;
    try {
      const result = parseMachineCheck(await this.bridge.invoke<unknown>("local_check"));
      if (result) rows = toolRows(result.checks);
      else error = "unreadable answer";
    } catch (e) {
      error = String(e);
    }
    // A newer check answers for this one.
    if (run !== this.latest) return;
    this.rows.set(rows);
    this.error.set(error);
    this.running.set(false);
  }
}
