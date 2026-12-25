import { computed, Directive, inject, untracked, type Signal } from "@angular/core";
import { HX_FLOW_NODE_SIZE, HxFlow } from "@gravionlabs/helix-flow";

interface Point {
  x: number;
  y: number;
}

interface Size {
  width: number;
  height: number;
}

interface Layout {
  nodes: { position: Point }[];
  bounds: Point & Size;
}

/** The members of `hx-flow` that it has no input for. */
interface HxFlowInternals {
  nodeSize: () => Size;
  layout: Signal<Layout>;
}

/** How much closer than in the package: 56 instead of 96 between ranks, 24 instead of 56 in one. */
const RANK_CLOSER = 96 - 56;
const NODE_CLOSER = 56 - 24;

/**
 * Places the nodes of an `hx-flow` closer together. The layout depends only on the sum of node size
 * and gap: nodes laid out smaller by the difference are as far apart as nodes of the full size with
 * the smaller gaps. The way points of edges are not adapted; `appFlowEdges` does not use them.
 */
@Directive({ selector: "hx-flow[appFlowSpacing]" })
export class FlowSpacing {
  constructor() {
    const flow = inject(HxFlow);
    const internals = flow as unknown as HxFlowInternals;
    const original = internals.layout;
    const size = HX_FLOW_NODE_SIZE;
    // Only the layout sees the smaller size; the template draws the nodes with the full one.
    let placing = false;
    internals.nodeSize = () => {
      if (!placing) return size;
      const [x, y] =
        flow.direction() === "LR" ? [RANK_CLOSER, NODE_CLOSER] : [NODE_CLOSER, RANK_CLOSER];
      return { width: size.width - x, height: size.height - y };
    };
    internals.layout = computed(() => {
      flow.nodes();
      flow.connections();
      flow.direction();
      placing = true;
      try {
        // Untracked: as a dependency it would be computed again before this function, with the full size.
        const placed = untracked(original);
        return {
          ...placed,
          bounds: around(
            placed.nodes.map((n) => n.position),
            size,
          ),
        };
      } finally {
        placing = false;
      }
    });
  }
}

/** The box around nodes of one size at `corners`. */
function around(corners: Point[], { width, height }: Size): Point & Size {
  if (!corners.length) return { x: 0, y: 0, width: 0, height: 0 };
  const xs = corners.map((p) => p.x);
  const ys = corners.map((p) => p.y);
  const x = Math.min(...xs);
  const y = Math.min(...ys);
  return { x, y, width: Math.max(...xs) + width - x, height: Math.max(...ys) + height - y };
}
