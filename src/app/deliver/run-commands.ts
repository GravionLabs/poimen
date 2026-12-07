import { Injectable, inject, signal } from "@angular/core";
import { Machines } from "../core/machines";
import { qualifyId } from "../core/snapshot";
import { TauriBridge } from "../core/tauri";
import { cardKey, type DeliverCard, type DeliverStatus } from "./deliver-status";

/**
 * Run commands of agent-events (ADR 0005 there, `jsonl-file` binding): poimen writes
 * `<run>.commands/<id>.json` next to a run (`deliver_run_command`; for a run on a machine, that
 * machine's server writes it, #1600) and shows what the run's events say about it. A command takes
 * effect only when `command.accepted` appears; nothing here assumes it did (#747).
 */

/** The outcome of one command in the run state (`commands`), from its first `command.*` event. */
export interface CommandOutcome {
  command: string;
  status: "accepted" | "applied" | "rejected";
  reason: string | null;
  text: string | null;
}

const STATUSES: readonly string[] = ["accepted", "applied", "rejected"];

const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

export function parseAccepts(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((t): t is string => typeof t === "string" && t !== "") : [];
}

export function parseCommands(v: unknown): CommandOutcome[] {
  if (!Array.isArray(v)) return [];
  return v.flatMap((c) => {
    if (!isObject(c)) return [];
    const command = str(c["command"]);
    const status = c["status"];
    if (!command || typeof status !== "string" || !STATUSES.includes(status)) return [];
    return [
      {
        command,
        status: status as CommandOutcome["status"],
        reason: str(c["reason"]),
        text: str(c["text"]),
      },
    ];
  });
}

/** What the backend answers for a server that does not know `run.command` (an older server). */
const UNKNOWN_METHOD = "unknown_method";

/** What a controller may offer for a run: only the listed types, only while it runs. */
export interface Controls {
  stop: boolean;
  answer: boolean;
}

/** The controls of a run, here or on a machine; a run without `accepts` has none. */
export function controlsOf(status: DeliverStatus): Controls {
  if (status.status !== "running") return { stop: false, answer: false };
  const accepts = status.accepts ?? [];
  return {
    stop: accepts.includes("run.stop"),
    answer: accepts.includes("attention.answer"),
  };
}

/** What was sent: remembered by the id of the command file, for the outcome to be looked up. */
export interface Sent {
  id: string;
  /** The {@link cardKey} of the run: the same id on two machines is two runs. */
  run: string;
  /** "Stop after this task", "Stop now" or "Answer to <attention>". */
  label: string;
  /** The key of the control it came from (`stop` or `answer:<attention>`). */
  control: string;
  /** The write failed: the command never reached the run. */
  error?: string;
}

/** `pending` until the run says anything of the command. */
export type Outcome =
  | { state: "failed"; text: string }
  | { state: "pending" | "accepted" | "applied" }
  | { state: "rejected"; text: string };

export function outcomeOf(sent: Sent, commands: readonly CommandOutcome[] | undefined): Outcome {
  if (sent.error) return { state: "failed", text: sent.error };
  const c = commands?.find((o) => o.command === sent.id);
  if (!c) return { state: "pending" };
  if (c.status === "rejected") {
    return { state: "rejected", text: c.text ?? c.reason ?? "no reason given" };
  }
  return { state: c.status };
}

/** The sentence a control shows for an outcome. */
export function outcomeLabel(sent: Sent, outcome: Outcome): string {
  switch (outcome.state) {
    case "failed":
      return `${sent.label}: not sent (${outcome.text})`;
    case "pending":
      return `${sent.label}: sent, waiting for the run`;
    case "accepted":
      return `${sent.label}: accepted by the run`;
    case "applied":
      return `${sent.label}: applied`;
    case "rejected":
      return `${sent.label}: rejected (${outcome.text})`;
  }
}

export type CommandRequest =
  | { type: "run.stop"; when: "after-task" | "now" }
  | {
      type: "attention.answer";
      attention: string;
      text: string;
      choice?: string;
    };

/** The commands sent from this window, newest last, per run. */
@Injectable({ providedIn: "root" })
export class RunCommands {
  private readonly bridge = inject(TauriBridge);
  private readonly machines = inject(Machines);
  /** The machines whose server does not know `run.command`, with the version that said so. */
  private readonly tooOld = signal<ReadonlyMap<string, string>>(new Map());
  private readonly sentList = signal<readonly Sent[]>([]);
  readonly sent = this.sentList.asReadonly();

  /**
   * Why a command cannot reach the run now: its machine is not connected, or runs a server without
   * `run.command` (until it connects with another version). `null` for a run on this machine.
   */
  blockedReason(card: DeliverCard): string | null {
    const name = card.machine;
    if (name === undefined) return null;
    const blocked = this.machines.blockedReason(qualifyId(name, card.run));
    if (blocked) return blocked;
    const old = this.tooOld().get(name);
    return old !== undefined && old === this.serverVersion(name)
      ? `The poimen-server on ${name} is too old for run commands: update it`
      : null;
  }

  private serverVersion(name: string): string | undefined {
    const m = this.machines.machines().find((x) => x.name === name);
    return m?.state === "connected" ? m.serverVersion : undefined;
  }

  /** The latest command of `control` for the run of `card`. */
  latest(card: DeliverCard, control: string): Sent | undefined {
    const run = cardKey(card);
    return this.sentList()
      .filter((s) => s.run === run && s.control === control)
      .at(-1);
  }

  /** Sends the command; resolves to whether it was written. */
  async send(
    card: DeliverCard,
    request: CommandRequest,
    label: string,
    control: string,
  ): Promise<boolean> {
    const base = { run: cardKey(card), label, control };
    const machine = card.machine;
    const version = machine === undefined ? undefined : this.serverVersion(machine);
    try {
      const blocked = this.blockedReason(card);
      if (blocked) throw blocked;
      const id = await this.bridge.invoke<string>("deliver_run_command", {
        root: card.root,
        run: card.run,
        ...(machine === undefined ? {} : { machine }),
        request,
        ts: new Date().toISOString(),
      });
      this.sentList.update((l) => [...l, { ...base, id }]);
      return true;
    } catch (e) {
      if (machine !== undefined && version !== undefined && e === UNKNOWN_METHOD) {
        // Not an outcome of this command: the controls are disabled with the reason.
        this.tooOld.update((m) => new Map(m).set(machine, version));
        return false;
      }
      const error = typeof e === "string" ? e : e instanceof Error ? e.message : "write failed";
      this.sentList.update((l) => [...l, { ...base, id: "", error }]);
      return false;
    }
  }
}
