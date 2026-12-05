import { Directive, TemplateRef, inject, input } from "@angular/core";
import { PanelViews } from "./panel-views";

/** Marks the icon template of the rail item of one view (`app.html` lists one per view). */
@Directive({ selector: "ng-template[appRailIcon]" })
export class RailIcon {
  readonly view = input.required<string>({ alias: "appRailIcon" });
  private readonly template = inject<TemplateRef<unknown>>(TemplateRef);
  private readonly views = inject(PanelViews);

  constructor() {
    this.views.registerIcon(this.view, this.template);
  }
}
