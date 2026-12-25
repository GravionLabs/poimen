import { afterRenderEffect, Directive, ElementRef, inject, Input, signal } from "@angular/core";

/**
 * Makes the box `hx-flow` puts around a node a button with a tab stop only when the node opens
 * something: the package makes every node one and has no flag for it. Else it is a named group,
 * so its name is still read out and its own buttons are not inside a button.
 */
@Directive({ selector: "[appFlowNodeRole]" })
export class FlowNodeRole {
  private readonly opens = signal(false);
  @Input({ required: true }) set appFlowNodeRole(value: boolean) {
    this.opens.set(value);
  }

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    // After the render: the template of a node is put into its box only then.
    afterRenderEffect(() => {
      const opens = this.opens();
      const box = host.closest(".hx-flow-node");
      if (!box) return;
      box.setAttribute("role", opens ? "button" : "group");
      if (opens) box.setAttribute("tabindex", "0");
      else box.removeAttribute("tabindex");
    });
  }
}
