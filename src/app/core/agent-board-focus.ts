import { Injectable, signal } from "@angular/core";

/** The shortcut of the Agents tab asks its search field for the focus (#1372); a counter, so each ask counts. */
@Injectable({ providedIn: "root" })
export class AgentBoardFocus {
  readonly asked = signal(0);

  ask(): void {
    this.asked.update((n) => n + 1);
  }
}
