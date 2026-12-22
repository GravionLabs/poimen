import type { WritableSignal } from "@angular/core";

/**
 * Runs `read` one at a time. A call during a run is not dropped: `read` runs once more after it,
 * with the inputs of then, and both callers wait for that last run. `fresh` carries over to the
 * next run. `read` handles its own errors.
 */
export function queuedRead(
  loading: WritableSignal<boolean>,
  read: (fresh: boolean) => Promise<void>,
): (fresh?: boolean) => Promise<void> {
  let running: Promise<void> | null = null;
  let again = false;
  let freshAsked = false;
  const run = async (): Promise<void> => {
    loading.set(true);
    try {
      do {
        const fresh = freshAsked;
        again = freshAsked = false;
        await read(fresh);
      } while (again);
    } finally {
      running = null;
      loading.set(false);
    }
  };
  return (fresh = false) => {
    freshAsked ||= fresh;
    if (running) {
      again = true;
      return running;
    }
    return (running = run());
  };
}
