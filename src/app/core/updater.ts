import { Injectable, inject, signal } from "@angular/core";
import { HX_UPDATE_BACKEND, type HxUpdateBackend } from "@gravionlabs/helix-app";
import { QuitGuard } from "./quit-guard";
import { TauriBridge } from "./tauri";

/** A newer release than the running app (wire shape of `updater.rs`). */
export interface UpdateInfo {
  version: string;
  currentVersion?: string;
  notes: string | null;
  date: string | null;
}

/**
 * `install` checks again before it downloads and resolves with the release it installed, or `null`
 * when the app is current (nothing is installed then). `onFound` hears the same before the download,
 * only to show the version meanwhile: it is not ordered against the result.
 */
export interface PoimenUpdateBackend extends Omit<HxUpdateBackend, "install"> {
  install(
    onProgress?: (percent: number | null) => void,
    onFound?: (info: UpdateInfo | null) => void,
  ): Promise<UpdateInfo | null>;
}

/**
 * poimen's update backend (#932): the commands `update_check` and `update_install` instead of the
 * JS updater plugin. `update_install` installs and restarts in one command, so `relaunch` has
 * nothing left to do.
 */
export function poimenUpdateBackend(bridge: TauriBridge): PoimenUpdateBackend {
  return {
    check: () => bridge.invoke<UpdateInfo | null>("update_check"),
    install: (_onProgress, onFound) =>
      bridge.invoke<UpdateInfo | null>("update_install", {
        found: bridge.channel<UpdateInfo | null>((info) => onFound?.(info)),
      }),
    relaunch: () => Promise.resolve(),
  };
}

/** Provides {@link poimenUpdateBackend} as `HX_UPDATE_BACKEND`. */
export const POIMEN_UPDATE_BACKEND_PROVIDER = {
  provide: HX_UPDATE_BACKEND,
  useFactory: () => poimenUpdateBackend(inject(TauriBridge)),
};

/** Which step failed: the check, or the download and install. */
export type UpdateStep = "check" | "install";

export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  | { kind: "available"; info: UpdateInfo }
  | { kind: "installing"; info: UpdateInfo }
  /** `info` is the update offered again after a failed install; `null` after a failed check. */
  | { kind: "error"; step: UpdateStep; message: string; info: UpdateInfo | null };

/**
 * Shown with the update before it is installed: the update replaces the app, not the running
 * server, but restarting the server (offered afterwards when it is older) ends every terminal.
 */
export const SERVER_RESTART_NOTE =
  "poimen-server keeps your terminals running during the update. A newer server only starts when you restart it, and restarting ends all terminals.";

/** The headline of a failed step. */
export function errorTitle(step: UpdateStep): string {
  return step === "check" ? "Update check failed" : "Update failed";
}

/** An error value as text. */
function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  return error instanceof Error ? error.message : JSON.stringify(error);
}

/**
 * Self-update from the latest GitHub release, through `HX_UPDATE_BACKEND`. `HxUpdateService` is not
 * used: after a failed install it drops the found update (a retry would need a new check) and it
 * reads version and channel synchronously. It only talks to the network when the user asks
 * (`check`); `install` downloads, verifies, installs and restarts (the app does not come back
 * from a successful install). The install checks again, so it may find a newer release than the
 * one shown, or none. After a failed install the update stays offered; a retry checks again.
 */
@Injectable({ providedIn: "root" })
export class Updater {
  private readonly backend = inject(HX_UPDATE_BACKEND) as unknown as PoimenUpdateBackend;
  private readonly quitGuard = inject(QuitGuard, { optional: true });
  private readonly _state = signal<UpdateState>({ kind: "idle" });
  readonly state = this._state.asReadonly();
  /** An install is waiting for the quit confirmation. */
  private confirming = false;

  async check(): Promise<void> {
    if (this.busy()) return;
    this._state.set({ kind: "checking" });
    try {
      const info = (await this.backend.check()) as UpdateInfo | null;
      this._state.set(info ? { kind: "available", info } : { kind: "current" });
    } catch (error) {
      this._state.set({ kind: "error", step: "check", message: errorText(error), info: null });
    }
  }

  async install(): Promise<void> {
    if (this.busy()) return;
    const current = this._state();
    const info = current.kind === "available" || current.kind === "error" ? current.info : null;
    if (!info) return;
    // The install restarts the app.
    if (this.quitGuard) {
      this.confirming = true;
      try {
        if (!(await this.quitGuard.confirm())) return;
      } finally {
        this.confirming = false;
      }
    }
    this._state.set({ kind: "installing", info });
    // The version a retry offers: the fresh one, once the channel has named it.
    let fresh = info;
    const show = (found: UpdateInfo | null): void => {
      if (!found) return;
      fresh = found;
      // The message can arrive after the command has failed.
      const state = this._state();
      if (state.kind === "installing") this._state.set({ kind: "installing", info: found });
      else if (state.kind === "error") this._state.set({ ...state, info: found });
    };
    try {
      const installed = await this.backend.install(undefined, show);
      this._state.set(installed ? { kind: "installing", info: installed } : { kind: "current" });
    } catch (error) {
      this._state.set({ kind: "error", step: "install", message: errorText(error), info: fresh });
    }
  }

  private busy(): boolean {
    const kind = this._state().kind;
    return this.confirming || kind === "checking" || kind === "installing";
  }
}
