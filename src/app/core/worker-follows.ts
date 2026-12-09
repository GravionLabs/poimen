import { createEnvironmentInjector, signal, type EnvironmentInjector } from "@angular/core";
import type { RunWorkerSession } from "../deliver/run-wire";
import { Subagents } from "./transcripts";

interface Followed {
  injector: EnvironmentInjector;
  subagents: Subagents;
}

/**
 * The expanded workers of a run graph (#1696): each has its own `Subagents`, so its own backend
 * watch. A watch lives only as long as its entry: destroying the entry's injector stops it. The
 * owner calls `clear` when its view closes.
 */
export class WorkerFollows {
  private readonly followed = signal<ReadonlyMap<string, Followed>>(new Map());

  constructor(private readonly parent: EnvironmentInjector) {}

  /** The followed session of the worker `key`, `undefined` while it is collapsed. */
  get(key: string): Subagents | undefined {
    return this.followed().get(key)?.subagents;
  }

  toggle(key: string, session: RunWorkerSession): void {
    const next = new Map(this.followed());
    const open = next.get(key);
    if (open) {
      next.delete(key);
      open.injector.destroy();
    } else {
      const injector = createEnvironmentInjector([Subagents], this.parent);
      const subagents = injector.get(Subagents);
      next.set(key, { injector, subagents });
      void subagents.followSession(session);
    }
    this.followed.set(next);
  }

  /** Follows the session of the expanded worker `key` again, after its watch failed. */
  retry(key: string, session: RunWorkerSession): void {
    void this.get(key)?.followSession(session);
  }

  /** Stops every watch whose key is not in `keys`: its worker is no longer shown. */
  keep(keys: ReadonlySet<string>): void {
    const next = new Map(this.followed());
    for (const [key, { injector }] of next) {
      if (keys.has(key)) continue;
      next.delete(key);
      injector.destroy();
    }
    if (next.size !== this.followed().size) this.followed.set(next);
  }

  clear(): void {
    this.keep(new Set());
  }
}
