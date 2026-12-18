/** Small readings of a run as the backend and the legacy status file send it. */

import type { Tone } from "./deliver-status";

const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

const TONES: readonly Tone[] = ["neutral", "info", "success", "warning", "danger"];

/** Only a `/pull/<n>` URL is a pull request; the producer once wrote the issue URL (#538). */
export const asPullUrl = (v: unknown): string | null =>
  typeof v === "string" && /\/pull\/\d+\/?$/.test(v) ? v : null;

/**
 * `run.finished` lists the open tasks as cancelled (agent-events 0.3, #1408); `leftOpen` has them
 * as they were, and the views show those as left open.
 */
export function withLeftOpen(run: unknown): unknown {
  if (!isObject(run)) return run;
  const left = run["leftOpen"];
  const finished = run["finished"];
  if (!Array.isArray(left) || !isObject(finished)) return run;
  const open = new Set(left.map((t: unknown) => (isObject(t) ? t["task"] : null)));
  const cancelled = finished["cancelled"];
  return {
    ...run,
    tasks: left,
    finished: {
      ...finished,
      cancelled: Array.isArray(cancelled)
        ? cancelled.filter((t: unknown) => !(isObject(t) && open.has(t["task"])))
        : [],
    },
  };
}

/** One event of a run, as the Events tab of the bottom panel lists it. */
export interface RunEventRow {
  seq: number | null;
  ts: string | null;
  type: string;
  tone: Tone;
  task: string | null;
  step: string | null;
  outcome: string | null;
  link: string | null;
  /** Core `reason` of the event (#781). */
  reason?: string | null;
  /** Core `text` of the event. */
  text?: string | null;
  /** Title (else id) of the event's `subject`. */
  subject?: string | null;
  worker?: RunWorker; // a `deliver.worker` row (#1738)
  workerSession?: RunWorkerSession; // a `deliver.session` row (#1696)
  denied?: RunDenied; // a `sandbox.denied` row (#2165)
}

/** A host a sandbox refused (#2165). */
export interface RunDenied {
  host: string;
  port: number;
  profile: string;
}

function deniedOf(v: unknown): RunDenied | undefined {
  if (!isObject(v)) return undefined;
  const [host, profile, port] = [str(v["host"]), str(v["profile"]), v["port"]];
  if (!host || !profile || !Number.isInteger(port)) return undefined;
  return { host, profile, port: port as number };
}

/** The worker session of a `deliver.worker` event (#1738). */
export interface RunWorker {
  name: string;
  role: string;
  handle: string;
  /** The agent session id, once the deliver skill knows it. */
  session?: string;
}

/** The agent session of a worker, from a `deliver.session` event (#1696). */
export interface RunWorkerSession {
  handle: string;
  /** `claude` or `copilot`. */
  harness: string;
  id: string;
  cwd: string;
}

const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

function workerOf(v: unknown): RunWorker | undefined {
  if (!isObject(v)) return undefined;
  const [name, role, handle] = [str(v["name"]), str(v["role"]), str(v["handle"])];
  if (!name || !role || !handle) return undefined;
  const session = str(v["session"]);
  return { name, role, handle, ...(session ? { session } : {}) };
}

function workerSessionOf(v: unknown): RunWorkerSession | undefined {
  if (!isObject(v)) return undefined;
  const [handle, harness, id] = [str(v["handle"]), str(v["harness"]), str(v["id"])];
  if (!handle || !harness || !id) return undefined;
  return { handle, harness, id, cwd: str(v["cwd"]) ?? "" };
}

/** The event rows of a run; an entry without a `type` is skipped. */
export function eventRows(value: unknown): RunEventRow[] {
  if (!Array.isArray(value)) return [];
  const rows: RunEventRow[] = [];
  for (const v of value) {
    if (!isObject(v) || typeof v["type"] !== "string") continue;
    const worker = workerOf(v["worker"]);
    const workerSession = workerSessionOf(v["workerSession"]);
    const denied = deniedOf(v["denied"]);
    rows.push({
      seq: Number.isInteger(v["seq"]) && (v["seq"] as number) >= 0 ? (v["seq"] as number) : null,
      ts: str(v["ts"]),
      type: v["type"],
      tone: TONES.includes(v["tone"] as Tone) ? (v["tone"] as Tone) : "neutral",
      task: str(v["task"]),
      step: str(v["step"]),
      outcome: str(v["outcome"]),
      link: str(v["link"]),
      reason: str(v["reason"]),
      text: str(v["text"]),
      subject: str(v["subject"]),
      ...(worker ? { worker } : {}),
      ...(workerSession ? { workerSession } : {}),
      ...(denied ? { denied } : {}),
    });
  }
  return rows;
}
