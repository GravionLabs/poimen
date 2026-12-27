import { DestroyRef, Injectable, inject } from "@angular/core";
import type { StatusChange } from "./attention";
import { Machines } from "./machines";
import { Sounds, soundChanges } from "./sounds";
import { SystemNotifications } from "./system-notifications";
import { TauriBridge } from "./tauri";

/** What calls for the user beside the marks: sounds and system notifications. */
@Injectable({ providedIn: "root" })
export class StatusAlerts {
  private readonly sounds = inject(Sounds);
  private readonly system = inject(SystemNotifications);
  private readonly machines = inject(Machines);
  private open: (paneId: string) => void = () => {};

  constructor() {
    // Only Windows sends it, for a click on a notification of a pane.
    const listening = inject(TauriBridge).listen<string>("system-notification-click", (id) =>
      this.open(id),
    );
    inject(DestroyRef).onDestroy(() => void listening.then((unlisten) => unlisten()));
  }

  /**
   * Takes the transitions of one snapshot, also an empty list; `viewed` are the panes on screen.
   * Remote agents count like local ones, but nothing plays for a pane being viewed, and nothing
   * plays or is shown for a machine that is not connected. A click on a notification calls the
   * `open` of the latest report with its pane.
   */
  report(
    observed: readonly StatusChange[],
    viewed: ReadonlySet<string>,
    open: (paneId: string) => void,
  ): void {
    this.open = open;
    const reason = (id: string) => this.machines.blockedReason(id);
    this.sounds.notify(soundChanges(observed, viewed, reason));
    this.system.notify(observed.filter((c) => reason(c.paneId) === null));
  }
}
