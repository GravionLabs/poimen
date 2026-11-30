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

/**
 * Asked by every action of the app that ends panes (#1406): unsaved files of their editors need a
 * choice first. Set by `UnsavedChanges`, like `QuitGuard`.
 */
@Injectable({ providedIn: "root" })
export class PaneCloseGuard {
  check: ((paneIds: readonly string[]) => Promise<boolean>) | null = null;

  /** Whether the panes may end now. */
  confirm(paneIds: readonly string[]): Promise<boolean> {
    return this.check?.(paneIds) ?? Promise.resolve(true);
  }
}
