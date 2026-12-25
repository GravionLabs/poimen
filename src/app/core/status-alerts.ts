import { Injectable, inject } from "@angular/core";
import type { StatusChange } from "./attention";
import { Machines } from "./machines";
import { Sounds, soundChanges } from "./sounds";
import { SystemNotifications } from "./system-notifications";

/** What calls for the user beside the marks: sounds and system notifications. */
@Injectable({ providedIn: "root" })
export class StatusAlerts {
  private readonly sounds = inject(Sounds);
  private readonly system = inject(SystemNotifications);
  private readonly machines = inject(Machines);

  /**
   * Takes the transitions of one snapshot, also an empty list; `viewed` are the panes on screen.
   * Remote agents count like local ones, but nothing plays for a pane being viewed, and nothing
   * plays or is shown for a machine that is not connected.
   */
  report(observed: readonly StatusChange[], viewed: ReadonlySet<string>): void {
    const reason = (id: string) => this.machines.blockedReason(id);
    this.sounds.notify(soundChanges(observed, viewed, reason));
    this.system.notify(observed.filter((c) => reason(c.paneId) === null));
  }
}
