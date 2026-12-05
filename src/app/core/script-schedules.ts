import { DestroyRef, Injectable, inject } from "@angular/core";
import type { Space } from "./snapshot";
import type { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

/**
 * The directories of the spaces on this machine, each once. A remote space is left out: its
 * scripts are registered by the app's machine connection, with the machine (#1599).
 */
export function localScriptDirs(spaces: readonly Space[]): string[] {
  const dirs = spaces.filter((s) => s.machine === undefined && !!s.cwd).map((s) => s.cwd as string);
  return [...new Set(dirs)];
}

/**
 * Keeps the schedules of project agent scripts registered with the local poimen-server in line
 * with the schedule consent of `trustedScripts` (#1357, ADR 0020 "Limits and consent"): the app is
 * the source of the consent, the server keeps the registrations. `scripts_schedules_reconcile`
 * registers every consented, unchanged script of the given space directories and removes every
 * registration without a consent.
 */
@Injectable({ providedIn: "root" })
export class ScriptSchedules {
  private readonly bridge = inject(TauriBridge);

  /** For the life of the app: reconciles at the start of every server session. */
  follow(store: Pick<SpacesStore, "onSessionStart">, owner: DestroyRef): void {
    owner.onDestroy(
      store.onSessionStart((snapshot) => void this.reconcile(localScriptDirs(snapshot.spaces))),
    );
  }

  /** `false` when the server could not be brought in line; the next session start tries again. */
  async reconcile(dirs: readonly string[]): Promise<boolean> {
    try {
      await this.bridge.invoke("scripts_schedules_reconcile", { dirs });
      return true;
    } catch {
      // An older or unreachable server: it lists why a registration cannot run, and it never runs
      // a file whose hash it was not given.
      return false;
    }
  }
}
