import { DestroyRef, Injectable, inject, signal } from "@angular/core";
import { Bridge, Machine, MachineData } from "../bridge";
import { AgentDrafts } from "./agent-drafts";
import { apply, EMPTY, Snapshot } from "./machine-model";

/** What the phone knows of each paired machine, kept live by the core's lists and events. The
 * snapshot of a machine that went away stays, so its last state is shown with the mark. */
@Injectable({ providedIn: "root" })
export class Fleet {
  private readonly bridge = inject(Bridge);
  private readonly destroyRef = inject(DestroyRef);
  private readonly drafts = inject(AgentDrafts);
  private started = false;

  private readonly failure = signal<string | null>(null);
  /** Why the last start failed; `null` while one runs or once one worked. */
  readonly startError = this.failure.asReadonly();

  private readonly byMachine = signal<ReadonlyMap<string, Snapshot>>(new Map());
  readonly snapshots = this.byMachine.asReadonly();

  /** The connection of each machine as last listed. */
  private readonly connectionOf = signal<ReadonlyMap<string, number>>(new Map());

  /** The connection on which each machine refused this device a permission request: a device
   * cannot read its own `allow_approvals`, so the refusal tells it (owner decision 2026-12-18).
   * It holds until the next connection, whose number differs. */
  private readonly approvalsRefused = signal<ReadonlyMap<string, number>>(new Map());

  /** Whether `machineId` refused this device a permission request on this connection. */
  approvalsOff(machineId: string): boolean {
    const refused = this.approvalsRefused().get(machineId);
    return refused !== undefined && refused === this.connectionOf().get(machineId);
  }

  /** Notes the refusal of a permission request by `machineId` on the connection known now. A
   * reconnect not listed yet keys it to the old one, which lifts it early: the next tap asks
   * again, never the other way round. */
  refuseApprovals(machineId: string): void {
    const connection = this.connectionOf().get(machineId);
    if (connection === undefined) return;
    this.approvalsRefused.update((all) => new Map(all).set(machineId, connection));
  }

  /** Takes the connections of a fresh machine list: a refusal of an earlier connection is
   * forgotten, as the switch may have changed on the machine. */
  connections(machines: readonly Machine[]): void {
    const now = new Map(machines.map((m) => [m.machineId, m.connection]));
    this.connectionOf.set(now);
    const kept = [...this.approvalsRefused()].filter(([id, c]) => now.get(id) === c);
    if (kept.length !== this.approvalsRefused().size) this.approvalsRefused.set(new Map(kept));
  }

  /** Listens, then applies what the core sent before, then what arrived meanwhile: a list or a
   * status event carries the whole state, so one applied twice changes nothing. A start that
   * fails leaves no listener behind and sets `startError`, so that it can be run again. */
  async start(): Promise<void> {
    if (this.started) return;
    this.started = true;
    this.failure.set(null);
    let early: MachineData[] | null = [];
    let remove: (() => void) | undefined;
    try {
      const stop = await this.bridge.onMachineData((data) => {
        if (early) early.push(data);
        else this.receive([data]);
      });
      const forget = this.destroyRef.onDestroy(stop);
      remove = () => {
        forget();
        stop();
      };
      this.receive(await this.bridge.machineData());
      const arrived = early;
      early = null;
      this.receive(arrived);
    } catch (error) {
      remove?.();
      this.started = false;
      this.failure.set(String(error));
    }
  }

  private receive(data: readonly MachineData[]): void {
    if (data.length === 0) return;
    this.byMachine.update((all) => {
      const next = new Map(all);
      for (const d of data) next.set(d.machineId, apply(next.get(d.machineId) ?? EMPTY, d));
      return next;
    });
    for (const d of data) {
      if (d.kind !== "answer" || d.method !== "terminal.list") continue;
      const terminals = this.byMachine().get(d.machineId)?.terminals ?? [];
      this.drafts.keep(
        d.machineId,
        terminals.map((t) => t.id),
      );
    }
  }
}
