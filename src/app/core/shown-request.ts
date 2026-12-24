import { effect } from "@angular/core";

/** How long the buttons do nothing after the request on screen changed. */
export const SETTLE_MS = 500;

/**
 * Guards the answers of a dialog that shows one request of a queue: a click meant for the request
 * before, such as the second one of a double click, must not answer the one that took its place.
 * Create it in an injection context.
 */
export class ShownRequest {
  private since = performance.now();

  constructor(current: () => { id: string } | null) {
    let last: string | undefined;
    effect(() => {
      const id = current()?.id;
      if (id !== last) this.since = performance.now();
      last = id;
    });
  }

  /** Whether the request on screen was there long enough to be meant. */
  settled(): boolean {
    return performance.now() - this.since >= SETTLE_MS;
  }
}
