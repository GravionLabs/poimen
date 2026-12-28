import { effect, Signal, signal } from "@angular/core";

/** The time for a countdown, in milliseconds since the epoch: read again each second while `runs`
 * is true, and at once when a signal `runs` reads changes. Call it in an injection context. */
export function clock(runs: () => boolean): Signal<number> {
  const now = signal(Date.now());
  effect((onCleanup) => {
    if (!runs()) return;
    now.set(Date.now());
    const timer = setInterval(() => now.set(Date.now()), 1000);
    onCleanup(() => clearInterval(timer));
  });
  return now.asReadonly();
}

/** Whole seconds from `now` until `at`, never below zero. */
export function secondsLeft(at: number, now: number): number {
  return Math.max(0, Math.ceil((at - now) / 1000));
}
