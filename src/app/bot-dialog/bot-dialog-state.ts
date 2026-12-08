import { Injectable, signal } from "@angular/core";

/** Whether "New bot…" is open (#1841): the palette and the Scripts tab open it. */
@Injectable({ providedIn: "root" })
export class BotDialogState {
  private readonly _open = signal(false);
  readonly open = this._open.asReadonly();

  ask(): void {
    this._open.set(true);
  }

  close(): void {
    this._open.set(false);
  }
}
