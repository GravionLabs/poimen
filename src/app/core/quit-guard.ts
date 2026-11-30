import { Injectable } from "@angular/core";

/**
 * Asked by every action of the app that ends it (#1337). `UnsavedChanges` sets the check; this
 * service has no dependencies, so the actions do not need the editor.
 */
@Injectable({ providedIn: "root" })
export class QuitGuard {
  check: (() => Promise<boolean>) | null = null;

  /** Whether the app may end now. */
  confirm(): Promise<boolean> {
    return this.check?.() ?? Promise.resolve(true);
  }
}
