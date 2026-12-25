import { DestroyRef, Directive, ElementRef, inject } from "@angular/core";
import { HxFlow } from "@gravionlabs/helix-flow";

/** The zoom-out limit of the Flow tab; the package's own is 0.05. */
export const FLOW_MIN_SCALE = 0.25;
/** The room a fit leaves around the flow, both sides together; the package's own is 48. */
const FIT_PADDING = 24;

/** The members of `hx-flow` that it has no input for. */
interface HxFlowInternals {
  minScale: number;
  /** The nodes and direction the view was last fitted to; `null` before the first fit. */
  fitted: string | null;
  fit(animated?: boolean): void;
  /** Changes with the nodes and the direction. */
  shape(): string;
  layout(): { bounds: { x: number; y: number; width: number; height: number } };
  viewport(): ElementRef<HTMLElement>;
  show(position: { x: number; y: number }, scale: number, animated?: boolean): void;
  /** Whether the person allows animations. */
  motion(): boolean;
  /** Centers a focused node that is not wholly in view. */
  reveal(id: string, event: Event): void;
}

/**
 * Keeps zoom and position of an `hx-flow` across new data: the package fits again whenever a node is
 * added or removed, the Flow tab fits once. Automatic fits are the ones without animation; those of
 * a person (the `0` key, the Fit button) animate and pass.
 *
 * Keeps the position on a click, too: the package centers every focused node that is partly outside,
 * here only one focused without the pointer.
 */
@Directive({ selector: "hx-flow[appKeepView]", exportAs: "appKeepView" })
export class FlowKeepView {
  private readonly flow = inject(HxFlow);
  private readonly internals = this.flow as unknown as HxFlowInternals;
  /** The package has fitted a graph with nodes. */
  private done = false;

  constructor() {
    this.internals.minScale = FLOW_MIN_SCALE;
    this.internals.fit = (animated = true) => {
      if (animated || !this.done) this.fit(animated);
    };
    this.keepOnClick();
  }

  private keepOnClick(): void {
    const reveal = this.internals.reveal.bind(this.flow);
    // From a press to its click or the next key, a focus comes from the pointer.
    let pointer = false;
    this.internals.reveal = (id, event) => {
      if (!pointer) reveal(id, event);
    };
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    const released = () => (pointer = false);
    host.addEventListener("pointerdown", () => (pointer = true), true);
    host.addEventListener("click", released, true);
    document.addEventListener("keydown", released, true);
    inject(DestroyRef).onDestroy(() => document.removeEventListener("keydown", released, true));
  }

  /** Shows the whole flow, never larger than 100 %. */
  fit(animated = true): void {
    const view = this.internals.viewport().nativeElement;
    const { clientWidth, clientHeight } = view;
    // No size, or the styles of the package are not there yet: it asks again on the next resize.
    if (!clientWidth || !clientHeight || getComputedStyle(view).position === "static") return;
    this.internals.fitted = this.internals.shape();
    if (!this.flow.nodes().length) return;
    const { x, y, width, height } = this.internals.layout().bounds;
    const scale = Math.min(
      1,
      clientWidth / (width + FIT_PADDING),
      clientHeight / (height + FIT_PADDING),
    );
    this.internals.show(
      {
        x: (clientWidth - width * scale) / 2 - x * scale,
        y: (clientHeight - height * scale) / 2 - y * scale,
      },
      scale,
      animated && this.internals.motion(),
    );
    this.done = true;
  }

  zoomIn(): void {
    this.flow.zoomIn();
  }

  zoomOut(): void {
    this.flow.zoomOut();
  }
}
