import { DestroyRef, Injectable, computed, effect, inject, signal, Injector } from "@angular/core";
import { SafeOutputs } from "../safe-outputs-dialog/safe-outputs";
import type { BackendEvent } from "./backend";
import { NotificationCenter } from "./notification-center";
import { TauriBridge } from "./tauri";

/** How often the list is read again without an event: a preview also expires with time. */
export const SAFE_OUTPUTS_POLL_MS = 60_000;

/** A run as `scripts_safe_outputs` answers it (`SafeOutputRun` of `poimen-protocol`). */
export interface SafeOutputRunInfo {
  run: string;
  workflow: string;
  dir?: string;
  triggered?: boolean;
  ended_ms?: number;
  expired?: boolean;
  /** The stored preview cannot be read (#2217); it has no items and no workflow. */
  lost?: boolean;
  items?: { id: number; done?: boolean }[];
}

/** A triggered run whose preview waits for the user, or expired. */
export interface WaitingRun {
  run: string;
  /** The file name of the workflow. */
  name: string;
  dir: string;
  /** The items neither applied nor dropped. */
  open: number;
  expired: boolean;
  lost: boolean;
  /** Its terminal ended: the preview is complete. */
  ended: boolean;
}

/** The triggered runs with something to show: open items, or a preview that expired or was lost. */
export function waitingRuns(runs: readonly SafeOutputRunInfo[]): WaitingRun[] {
  return runs
    .filter((r) => r.triggered === true)
    .map((r) => ({
      run: r.run,
      name: r.workflow.split(/[\\/]/).pop() || r.run,
      dir: r.dir ?? "",
      open: (r.items ?? []).filter((i) => !i.done).length,
      expired: r.expired === true,
      lost: r.lost === true,
      ended: r.ended_ms !== undefined,
    }))
    .filter((r) => r.lost || r.expired || r.open > 0)
    .reverse();
}

/**
 * The previews of triggered gh-aw runs (#2200, ADR 0040): nobody watched these runs, so their safe
 * outputs wait in `poimen-server` for the Runs view and the notification center. The server holds
 * them and expires them; this only reads.
 */
@Injectable({ providedIn: "root" })
export class SafeOutputRuns {
  private readonly bridge = inject(TauriBridge);
  private readonly center = inject(NotificationCenter);
  private readonly injector = inject(Injector);
  private readonly _runs = signal<WaitingRun[]>([]);
  readonly runs = computed(() => this._runs());
  /** The runs a notification was made for. */
  private readonly told = new Set<string>();

  /** For the life of the app: reads at the ends of terminals, at new items and every minute. */
  follow(owner: DestroyRef): void {
    const outputs = this.injector.get(SafeOutputs);
    const stop = this.bridge.listen<BackendEvent>("backend", (event) => {
      if (event.kind === "terminal.exited" || event.kind === "scripts.safe_output_added") {
        void this.refresh();
      }
    });
    const timer = setInterval(() => void this.refresh(), SAFE_OUTPUTS_POLL_MS);
    // Also after a preview closed: what was applied or dropped there is gone from the list.
    const closed = effect(
      () => {
        if (outputs.open() === null) void this.refresh();
      },
      { injector: this.injector },
    );
    owner.onDestroy(() => {
      clearInterval(timer);
      closed.destroy();
      void stop?.then((unlisten) => unlisten());
    });
  }

  async refresh(): Promise<void> {
    let runs: unknown;
    try {
      runs = await this.bridge.invoke("scripts_safe_outputs", {});
    } catch {
      return; // An unreachable or older server; the next read tries again.
    }
    if (!Array.isArray(runs)) return;
    const waiting = waitingRuns(runs as SafeOutputRunInfo[]);
    this._runs.set(waiting);
    const news = waiting.filter((r) => r.ended && !r.expired && !this.told.has(r.run));
    for (const run of news) this.told.add(run.run);
    this.center.recordSafeOutputs(news, Date.now());
  }

  /** Opens the preview of a run. */
  review(run: string, dir: string): void {
    void this.injector.get(SafeOutputs).show(run, dir);
  }
}
