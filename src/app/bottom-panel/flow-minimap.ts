import {
  afterNextRender,
  ApplicationRef,
  type ComponentRef,
  createComponent,
  DestroyRef,
  Directive,
  ElementRef,
  EnvironmentInjector,
  inject,
  type Injector,
} from "@angular/core";
import { FMinimapComponent } from "@foblex/flow";
import { HxFlow } from "@gravionlabs/helix-flow";

/** The smallest part of the canvas the minimap shows: a small graph does not fill it. */
const MINIMAP_MIN_SIZE = 600;

/**
 * Adds the minimap to an `hx-flow`. It has to be inside the `f-flow` of the package, which has no
 * slot for it, so it is created there with the injector of the canvas.
 */
@Directive({ selector: "hx-flow[appFlowMinimap]" })
export class FlowMinimap {
  constructor() {
    const flow = inject(HxFlow);
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    const app = inject(ApplicationRef);
    const environmentInjector = inject(EnvironmentInjector);
    let minimap: ComponentRef<FMinimapComponent> | undefined;
    afterNextRender(() => {
      const canvas = (flow as unknown as { canvas(): { _injector: Injector } }).canvas();
      minimap = createComponent(FMinimapComponent, {
        environmentInjector,
        elementInjector: canvas._injector,
      });
      minimap.setInput("fMinSize", MINIMAP_MIN_SIZE);
      host.querySelector("f-flow")!.append(minimap.location.nativeElement);
      app.attachView(minimap.hostView);
    });
    inject(DestroyRef).onDestroy(() => minimap?.destroy());
  }
}
