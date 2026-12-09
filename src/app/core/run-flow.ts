import {
  runState,
  runTitle,
  startedAt,
  type DeliverStatus,
  type RunEventRow,
  type Tone,
} from "../deliver/deliver-status";
import type { RunWorkerSession } from "../deliver/run-wire";
import { MAIN_NODE_ID, type FlowGraph, type FlowNode } from "./flow-graph";

// The run of a script as a graph (#1695): the run as root, a node per task and under each task its
// steps in order, from the core event types only (`task.started`/`task.finished`,
// `step.started`/`step.finished`), plus a node per worker of the deliver profile (`deliver.worker`)
// with the agent session `deliver.session` names for it (#1696). Pure; the layout is
// `flow-layout.ts`, the view `bottom-panel/flow-view.ts`.

export interface RunFlowNode {
  id: string;
  kind: "run" | "task" | "step" | "worker";
  title: string;
  /** The state or outcome in words: `running`, `merged`, `failed`. */
  label: string;
  tone: Tone;
  /** The node has not finished: its duration follows the clock. */
  running: boolean;
  startedMs: number | null;
  /** `null` while running. */
  endedMs: number | null;
  /** The tokens of the run (`1.2M tokens`); empty elsewhere. */
  detail: string;
  /** The agent session of a worker whose transcript is on this computer: it can be expanded. */
  session?: RunWorkerSession;
}

export interface RunFlowEdge {
  id: string;
  from: string;
  to: string;
}

export interface RunFlow {
  nodes: RunFlowNode[];
  edges: RunFlowEdge[];
}

export const RUN_NODE_ID = "run";

/** The harnesses whose transcripts poimen reads. */
const FOLLOWED_HARNESSES: readonly string[] = ["claude", "copilot"];

const ms = (ts: string | null | undefined): number | null => {
  const t = ts ? Date.parse(ts) : NaN;
  return Number.isFinite(t) ? t : null;
};

const sentence = (row: RunEventRow): string => row.text || row.reason || row.outcome || "";

/** The tone of a finished node: that of its finishing event, else from the outcome. */
function finishTone(row: RunEventRow): Tone {
  if (row.tone !== "neutral") return row.tone;
  switch (row.outcome) {
    case "succeeded":
      return "success";
    case "failed":
      return "danger";
    case "cancelled":
    case "skipped":
      return "warning";
    default:
      return "neutral";
  }
}

/**
 * The graph of `status`: run, tasks (in order of their start), steps under their task. A step
 * repeated (a fix round) is a node of its own. A task or step without a finish is `running` while
 * the run runs and its task is open, else it keeps a plain `open`. `tokens` is the run's total
 * text, empty when unknown. A worker hangs under the step it belongs to (else its task) and lasts
 * as long as that node. A worker of a `remote` run has no session: its transcript is on the
 * machine.
 */
export function buildRunFlow(
  status: DeliverStatus,
  root: string,
  now: number,
  tokens = "",
  remote = false,
): RunFlow {
  const state = runState(status, now);
  const live = state === "running";
  const nodes: RunFlowNode[] = [
    {
      id: RUN_NODE_ID,
      kind: "run",
      title: runTitle(status, root),
      label: state,
      tone:
        state === "succeeded"
          ? "success"
          : state === "failed"
            ? "danger"
            : state === "running"
              ? "info"
              : "warning",
      running: live,
      startedMs: ms(startedAt(status)),
      endedMs: live ? null : ms(status.updated),
      detail: tokens,
    },
  ];
  const edges: RunFlowEdge[] = [];
  const tasks = new Map<string, { node: RunFlowNode; last: string; open: RunFlowNode | null }>();
  const link = (from: string, to: string) => edges.push({ id: `${from}>${to}`, from, to });

  const workers = new Map<string, RunFlowNode>();
  const hangs: { node: RunFlowNode; parent: RunFlowNode }[] = [];

  for (const row of status.events) {
    const session = row.workerSession;
    if (session) {
      const worker = workers.get(session.handle);
      if (worker && !remote && FOLLOWED_HARNESSES.includes(session.harness))
        worker.session = session;
      continue;
    }
    const task = row.task;
    if (!task) continue;
    if (row.type === "task.started" && !tasks.has(task)) {
      const node: RunFlowNode = {
        id: `task:${task}`,
        kind: "task",
        title: row.subject || task,
        label: live ? "running" : "open",
        tone: "neutral",
        running: live,
        startedMs: ms(row.ts),
        endedMs: null,
        detail: "",
      };
      nodes.push(node);
      link(RUN_NODE_ID, node.id);
      tasks.set(task, { node, last: node.id, open: null });
    } else if (row.type === "task.finished") {
      const entry = tasks.get(task);
      if (!entry) continue;
      Object.assign(entry.node, {
        label: sentence(row) || "finished",
        tone: finishTone(row),
        running: false,
        endedMs: ms(row.ts),
      });
      // Whatever step is still open ended with its task.
      if (entry.open) Object.assign(entry.open, { label: "open", running: false });
      entry.open = null;
    } else if (row.type === "step.started" && row.step) {
      const entry = tasks.get(task);
      if (!entry) continue;
      const taskOpen = entry.node.running;
      if (entry.open) Object.assign(entry.open, { label: "done", running: false });
      const node: RunFlowNode = {
        id: `step:${task}:${nodes.length}`,
        kind: "step",
        title: row.step,
        label: taskOpen ? "running" : "open",
        tone: "neutral",
        running: taskOpen,
        startedMs: ms(row.ts),
        endedMs: null,
        detail: "",
      };
      nodes.push(node);
      link(entry.last, node.id);
      entry.last = node.id;
      entry.open = node;
    } else if (row.type === "deliver.worker" && row.worker) {
      const entry = tasks.get(task);
      if (!entry) continue;
      const step = row.step;
      // A step with a text is titled `name: text`.
      const parent =
        [...nodes]
          .reverse()
          .find(
            (n) =>
              n.id.startsWith(`step:${task}:`) &&
              step !== null &&
              (n.title === step || n.title.startsWith(`${step}:`)),
          ) ?? entry.node;
      const node: RunFlowNode = {
        id: `worker:${task}:${nodes.length}`,
        kind: "worker",
        title: row.worker.name,
        label: row.worker.role,
        tone: "neutral",
        running: false,
        startedMs: ms(row.ts),
        endedMs: null,
        detail: "",
      };
      nodes.push(node);
      link(parent.id, node.id);
      workers.set(row.worker.handle, node);
      hangs.push({ node, parent });
    } else if (row.type === "step.finished" && row.step) {
      const entry = tasks.get(task);
      const open = entry?.open;
      if (!entry || !open || open.title !== row.step) continue;
      Object.assign(open, {
        label: sentence(row) || "done",
        tone: finishTone(row),
        running: false,
        endedMs: ms(row.ts),
      });
      entry.open = null;
    }
  }
  for (const { node, parent } of hangs)
    Object.assign(node, { running: parent.running, endedMs: parent.endedMs });
  return { nodes, edges };
}

/** The duration of a node in ms: its span, or up to `now` while it runs; `null` when unknown. */
export function runFlowDuration(node: RunFlowNode, now: number): number | null {
  if (node.startedMs === null) return null;
  const end = node.endedMs ?? (node.running ? now : null);
  return end === null ? null : Math.max(0, end - node.startedMs);
}

/** An expanded worker's session: its own totals and the graph that hangs under the worker. */
export interface WorkerGraph extends FlowGraph {
  /** The main agent of the session; shown on the worker node itself. */
  main: FlowNode | null;
}

/**
 * The flow graph of a worker's session placed under the worker `workerId`: the worker takes the
 * place of the main agent, ids are made unique per worker. The subagent nodes open no transcript:
 * the Output tab follows the pane, not this session.
 */
export function underWorker(workerId: string, graph: FlowGraph): WorkerGraph {
  const id = (nodeId: string) => (nodeId === MAIN_NODE_ID ? workerId : `${workerId}/${nodeId}`);
  return {
    main: graph.nodes.find((n) => n.id === MAIN_NODE_ID) ?? null,
    nodes: graph.nodes
      .filter((n) => n.id !== MAIN_NODE_ID)
      .map((n) => ({ ...n, id: id(n.id), agentId: null })),
    edges: graph.edges.map((e) => ({
      id: id(e.id),
      from: id(e.from),
      to: id(e.to),
    })),
  };
}
