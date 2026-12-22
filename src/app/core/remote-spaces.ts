import { Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import {
  applyStatus,
  mergeSnapshots,
  qualifySnapshot,
  toSnapshot,
  type AgentStatus,
  type Snapshot,
  type WireSnapshot,
} from "./snapshot";
import { Machines, type MachineStatus } from "./machines";
import { TauriBridge } from "./tauri";

/** Delay that collapses a burst of events of a machine into one re-read. */
export const REMOTE_REFRESH_DEBOUNCE_MS = 80;

/** The snapshot of the machines: the last one read of each, qualified, for the views. */
export function remoteSnapshot(
  machines: readonly MachineStatus[],
  read: ReadonlyMap<string, Snapshot>,
): Snapshot {
  return mergeSnapshots(
    { spaces: [], tabs: [], terminals: [] },
    machines.flatMap((m) => {
      const snapshot = read.get(m.name);
      // Not connected: the last known spaces stay, without any status that could ring.
      return snapshot ? [qualifySnapshot(m.name, snapshot, m.state !== "connected")] : [];
    }),
  );
}

/** Payload of the `machine:event` Tauri event: an event of a machine's server. */
export interface MachineEvent {
  machine: string;
  kind: string;
  data: {
    terminal_id?: string;
    agent_status?: AgentStatus;
    agent_progress?: number;
    agent_kind?: string;
    agent_tone?: string;
    agent_title?: string;
  } | null;
}

/** A `machine_snapshot` call that has not answered yet. */
interface PendingRead {
  machine: string;
  /** Counts up with every read; a later one has the higher number. */
  number: number;
  changes: ((snapshot: Snapshot) => Snapshot)[];
}

/**
 * Spaces, tabs and terminals of the configured machines (#280). Each machine's server owns its
 * state: the snapshot is read through `machine_snapshot` when the machine connects and again,
 * debounced, after its events. A machine that drops keeps its last snapshot.
 */
@Injectable({ providedIn: "root" })
export class RemoteSpaces {
  private readonly bridge = inject(TauriBridge);
  private readonly machines = inject(Machines);
  private readonly read = signal<ReadonlyMap<string, Snapshot>>(new Map());
  private readonly timers = new Map<string, ReturnType<typeof setTimeout>>();
  private connected = new Set<string>();
  /**
   * The running reads with the status events that arrived since each started. An answer may be
   * older than they are, so they are applied to it again (the event has no `agent_status_since`).
   */
  private readonly running = new Set<PendingRead>();
  private started = 0;
  /** The number of the newest read whose answer is shown, per machine. */
  private readonly shown = new Map<string, number>();

  /** Spaces, tabs and terminals of every machine, ids qualified by the machine name. */
  readonly snapshot = computed(() => remoteSnapshot(this.machines.machines(), this.read()));

  /** The machines that are connected and whose snapshot was read. */
  readonly readMachines = computed<ReadonlySet<string>>(
    () =>
      new Set(
        this.machines
          .machines()
          .filter((m) => m.state === "connected" && this.read().has(m.name))
          .map((m) => m.name),
      ),
  );

  constructor() {
    // A machine that connects (or connects again) is read at once.
    effect(() => {
      const now = new Set(
        this.machines
          .machines()
          .filter((m) => m.state === "connected")
          .map((m) => m.name),
      );
      untracked(() => {
        for (const name of now) if (!this.connected.has(name)) void this.refresh(name);
        this.connected = now;
        // A removed machine leaves.
        const names = new Set(this.machines.machines().map((m) => m.name));
        const kept = [...this.read()].filter(([name]) => names.has(name));
        if (kept.length !== this.read().size) this.read.set(new Map(kept));
      });
    });
  }

  async start(): Promise<void> {
    await this.bridge.listen<MachineEvent>("machine:event", (event) => this.handle(event));
  }

  /** Reads the snapshot of `name`; a failure keeps the last one. */
  async refresh(name: string): Promise<void> {
    const pending: PendingRead = { machine: name, number: ++this.started, changes: [] };
    this.running.add(pending);
    try {
      const wire = await this.bridge.invoke<WireSnapshot>("machine_snapshot", { name });
      // A read that started later has answered already: this one is out of date.
      if (pending.number < (this.shown.get(name) ?? 0)) return;
      this.shown.set(name, pending.number);
      const snapshot = pending.changes.reduce((s, apply) => apply(s), toSnapshot(wire));
      this.read.update((m) => new Map(m).set(name, snapshot));
    } catch {
      // not connected or the read failed: the last known spaces stay
    } finally {
      this.running.delete(pending);
    }
  }

  private handle(event: MachineEvent): void {
    const { machine, kind, data } = event;
    if (kind === "terminal.agent_status_changed" && data?.terminal_id && data.agent_status) {
      const status = data.agent_status;
      const pane = data.terminal_id;
      const apply = (s: Snapshot) =>
        applyStatus(s, pane, status, undefined, {
          progress: data.agent_progress,
          kind: data.agent_kind,
          tone: data.agent_tone,
          title: data.agent_title,
        });
      this.read.update((m) => {
        const snapshot = m.get(machine);
        return snapshot ? new Map(m).set(machine, apply(snapshot)) : m;
      });
      for (const pending of this.running) {
        if (pending.machine === machine) pending.changes.push(apply);
      }
    }
    clearTimeout(this.timers.get(machine));
    this.timers.set(
      machine,
      setTimeout(() => {
        this.timers.delete(machine);
        void this.refresh(machine);
      }, REMOTE_REFRESH_DEBOUNCE_MS),
    );
  }
}
