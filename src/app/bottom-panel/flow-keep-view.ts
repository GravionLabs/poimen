import { DestroyRef, Directive, ElementRef, inject } from "@angular/core";
import { HxFlow } from "@gravionlabs/helix-flow";

/** The zoom-out limit of the Flow tab; the package's own is 0.05. */
export const FLOW_MIN_SCALE = 0.25;

/** The members of `hx-flow` that it has no input for. */
interface HxFlowInternals {
  minScale: number;
  /** The nodes and direction the view was last fitted to; `null` before the first fit. */
  fitted: string | null;
  fit(animated?: boolean): void;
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
  private readonly original = this.internals.fit.bind(this.flow);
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
    this.original(animated);
    this.done ||= this.internals.fitted !== null && this.flow.nodes().length > 0;
  }

  zoomIn(): void {
    this.flow.zoomIn();
  }

  zoomOut(): void {
    this.flow.zoomOut();
  }
}
