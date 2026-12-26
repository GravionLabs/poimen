import { afterNextRender, DestroyRef, Directive, ElementRef, inject } from "@angular/core";
import { HxFlow } from "@gravionlabs/helix-flow";

/**
 * Gives the dot background of an `hx-flow` the zoom and position of its canvas, as CSS variables:
 * the package draws no background and reports no change of its view.
 */
@Directive({ selector: "hx-flow[appFlowDots]" })
export class FlowDots {
  constructor() {
    const flow = inject(HxFlow);
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    let observer: MutationObserver | undefined;
    const follow = () => {
      const { position, scaledPosition, scale } = (
        flow as unknown as {
          canvas(): {
            transform: {
              position: { x: number; y: number };
              scaledPosition: { x: number; y: number };
              scale: number;
            };
          };
        }
      ).canvas().transform;
      host.style.setProperty("--flow-x", `${position.x + scaledPosition.x}px`);
      host.style.setProperty("--flow-y", `${position.y + scaledPosition.y}px`);
      host.style.setProperty("--flow-scale", `${scale}`);
    };
    // Every zoom, pan and fit, also a drag, ends in the style of the canvas element.
    afterNextRender(() => {
      const canvas = host.querySelector("f-canvas");
      if (!canvas) return;
      observer = new MutationObserver(follow);
      observer.observe(canvas, { attributes: true, attributeFilter: ["style"] });
      follow();
    });
    inject(DestroyRef).onDestroy(() => observer?.disconnect());
  }
}
