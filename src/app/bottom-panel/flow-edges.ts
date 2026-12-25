import { Directive } from "@angular/core";
import {
  CalculateSegmentLineData,
  F_CONNECTION_BUILDERS,
  type IFConnectionBuilder,
  type IFConnectionBuilderRequest,
} from "@foblex/flow";

/** How far an edge runs straight out of a node before it turns, and the radius of its corners. */
const EDGE_OFFSET = 24;
const EDGE_RADIUS = 8;

class SegmentBuilder implements IFConnectionBuilder {
  private readonly segments = new CalculateSegmentLineData();

  handle(request: IFConnectionBuilderRequest) {
    return this.segments.handle({
      ...request,
      waypoints: [],
      offset: EDGE_OFFSET,
      radius: EDGE_RADIUS,
    });
  }
}

/**
 * Draws the edges of an `hx-flow` in right-angled segments with rounded corners. The package names
 * its own line type `hx-flow-route`; a provider of a directive wins over the one of the component.
 */
@Directive({
  selector: "hx-flow[appFlowEdges]",
  providers: [
    { provide: F_CONNECTION_BUILDERS, useValue: { "hx-flow-route": new SegmentBuilder() } },
  ],
})
export class FlowEdges {}
