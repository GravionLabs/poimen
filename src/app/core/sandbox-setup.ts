import { Injectable, inject, signal } from "@angular/core";
import type { InstallPhase, InstallStep, StepProgress, StepStatus } from "./server-install";
import { TauriBridge } from "./tauri";

/** Whether a computer has a usable `srt`: the answer of `sandbox_status` (`sandbox_install.rs`). */
export interface SandboxStatus {
  /** `missing` also means a wrong version. */
  state: "ready" | "missing" | "unsupported";
  /** The pinned `srt` version. */
  version: string;
  path: string | null;
  reason: string | null;
  /** An `srt` of another version is there: the setup updates it. */
  outdated: boolean;
}

/** The key of this computer; a machine is keyed by its name, which is never empty. */
export const THIS_COMPUTER = "";

export interface SandboxEntry {
  status: SandboxStatus | null;
  /** `checking` reads, `installing` sets up this computer. */
  busy: "checking" | "installing" | null;
  error: string | null;
}

/** What the confirmation shows: the answer of `machine_sandbox_plan`. */
export interface SandboxPlan {
  machine: string;
  ssh: string;
  version: string;
  archive: string;
  origin: string;
  sha256: string;
  size: number;
  dir: string;
  steps: InstallStep[];
}

/** The open setup dialog of a machine. */
export interface SandboxDialog {
  machine: string;
  phase: InstallPhase;
  plan: SandboxPlan | null;
  steps: StepProgress[];
  error: string | null;
}

function parseStatus(raw: unknown): SandboxStatus | null {
  const r = raw as Partial<SandboxStatus> | null | undefined;
  if (r?.state !== "ready" && r?.state !== "missing" && r?.state !== "unsupported") return null;
  return {
    state: r.state,
    version: typeof r.version === "string" ? r.version : "",
    path: typeof r.path === "string" ? r.path : null,
    reason: typeof r.reason === "string" ? r.reason : null,
    outdated: r.outdated === true,
  };
}

function parsePlan(raw: unknown): SandboxPlan | null {
  const r = raw as Partial<SandboxPlan> | null | undefined;
  return r && Array.isArray(r.steps) && r.steps.length ? (r as SandboxPlan) : null;
}

/**
 * The setup of `srt`, the engine of the agent sandbox (ADR 0044): here directly, on a machine with
 * a plan that is confirmed first, as the server install. The app downloads and checks the archive;
 * the machine needs no internet.
 */
@Injectable({ providedIn: "root" })
export class SandboxSetup {
  private readonly bridge = inject(TauriBridge);
  private readonly _entries = signal<Readonly<Record<string, SandboxEntry>>>({});
  readonly entries = this._entries.asReadonly();
  private readonly _dialog = signal<SandboxDialog | null>(null);
  readonly dialog = this._dialog.asReadonly();
  private listening: Promise<unknown> | null = null;

  /** Looks `srt` up on this computer (`""`) or on the machine `key`. */
  async check(key: string): Promise<void> {
    await this.read(key, "checking", () =>
      key === THIS_COMPUTER
        ? this.bridge.invoke<unknown>("sandbox_status")
        : this.bridge.invoke<unknown>("machine_sandbox_status", { name: key }),
    );
  }

  /** Sets `srt` up on this computer. */
  async setupHere(): Promise<void> {
    await this.read(THIS_COMPUTER, "installing", () =>
      this.bridge.invoke<unknown>("sandbox_setup"),
    );
  }

  /** Opens the dialog of a machine and plans at once; nothing is written there. */
  async open(machine: string): Promise<void> {
    if (this._dialog()) return;
    this.listening ??= this.bridge.listen<unknown>("machine:sandbox_step", (raw) => this.step(raw));
    await this.listening;
    this._dialog.set({ machine, phase: "planning", plan: null, steps: [], error: null });
    try {
      const plan = parsePlan(
        await this.bridge.invoke<unknown>("machine_sandbox_plan", { name: machine }),
      );
      if (!plan) throw new Error("unreadable setup plan");
      // Cancelled meanwhile: drop the plan that just arrived.
      if (this._dialog()?.machine !== machine) return this.drop(machine);
      this.patch({
        phase: "confirm",
        plan,
        steps: plan.steps.map((s) => ({ ...s, status: "pending", output: "" })),
      });
    } catch (e) {
      if (this._dialog()?.machine === machine) this.patch({ phase: "failed", error: String(e) });
    }
  }

  /** The confirmation: the only place that writes anything on the machine. */
  async confirm(): Promise<void> {
    const d = this._dialog();
    if (!d || d.phase !== "confirm") return;
    this.patch({ phase: "running", error: null });
    try {
      await this.bridge.invoke("machine_sandbox_run", { name: d.machine });
      this.patch({ phase: "done" });
      await this.check(d.machine);
    } catch (e) {
      this.patch({ phase: "failed", error: String(e) });
    }
  }

  async cancel(): Promise<void> {
    const d = this._dialog();
    if (!d || d.phase === "running") return;
    this._dialog.set(null);
    if (d.phase === "confirm" || d.phase === "planning") await this.drop(d.machine);
  }

  private async drop(machine: string): Promise<void> {
    try {
      await this.bridge.invoke("machine_sandbox_cancel", { name: machine });
    } catch {
      // nothing to drop
    }
  }

  private async read(
    key: string,
    busy: "checking" | "installing",
    ask: () => Promise<unknown>,
  ): Promise<void> {
    if (this._entries()[key]?.busy) return;
    const status = this._entries()[key]?.status ?? null;
    this.set(key, { status, busy, error: null });
    try {
      const next = parseStatus(await ask());
      if (!next) throw new Error("unreadable sandbox status");
      this.set(key, { status: next, busy: null, error: null });
    } catch (e) {
      this.set(key, { status, busy: null, error: String(e) });
    }
  }

  private set(key: string, entry: SandboxEntry): void {
    this._entries.update((all) => ({ ...all, [key]: entry }));
  }

  private step(raw: unknown): void {
    const r = raw as { machine?: string; step?: string; status?: StepStatus; output?: string };
    const d = this._dialog();
    if (!d || r?.machine !== d.machine || !r.step || !r.status) return;
    this.patch({
      steps: d.steps.map((x) =>
        x.id === r.step ? { ...x, status: r.status!, output: r.output ?? "" } : x,
      ),
    });
  }

  private patch(p: Partial<SandboxDialog>): void {
    this._dialog.update((d) => (d ? { ...d, ...p } : d));
  }
}
