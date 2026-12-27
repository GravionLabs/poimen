import type { HxFlowTone } from "@gravionlabs/helix-flow";
import type { IconName } from "../ui/icon/icon";

/** How a node of a kind looks in the Flow tab; the table is in `docs/STYLEGUIDE.md`. */
export interface FlowKind {
  tone: HxFlowTone;
  icon: IconName;
  /** The word on the node. */
  word: string;
}

const KINDS = new Map<string, FlowKind>([
  ["main", { tone: "violet", icon: "target", word: "main" }],
  ["run", { tone: "violet", icon: "runs", word: "run" }],
  ["skill", { tone: "teal", icon: "puzzle", word: "skill" }],
  ["task", { tone: "teal", icon: "squareCheck", word: "task" }],
  ["agent", { tone: "blue", icon: "agent", word: "subagent" }],
  ["worker", { tone: "blue", icon: "agent", word: "worker" }],
  ["terminal", { tone: "orange", icon: "terminal", word: "started agent" }],
  ["step", { tone: "neutral", icon: "layers", word: "step" }],
]);

/** An unknown kind is neutral and keeps its own word. */
export function flowKind(kind: string): FlowKind {
  return KINDS.get(kind) ?? { tone: "neutral", icon: "circleHelp", word: kind };
}
