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
    const ok = check.status === "ok";
    return {
      id,
      label,
      state: ok ? "✓ ok" : "! missing",
      severity: ok ? "success" : "warn",
      detail: ok ? null : check.detail,
      fix: ok ? null : check.fix,
    };
  });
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
