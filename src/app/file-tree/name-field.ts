import { Directive, ElementRef, afterNextRender, inject } from "@angular/core";

/**
 * The name field of a row of the tree takes the focus once it shows. A rename keeps the extension
 * unless the user selects it too. A directive: the row is rendered by `hx-tree`, so a view query of
 * the tree does not see it in time.
 */
@Directive({ selector: "input[appNameField]" })
export class NameField {
  constructor() {
    const input = inject<ElementRef<HTMLInputElement>>(ElementRef).nativeElement;
    afterNextRender(() =>
      // After the closed menu gave the focus back to the row.
      queueMicrotask(() => {
        input.focus();
        const dot = input.value.lastIndexOf(".");
        input.setSelectionRange(0, dot > 0 ? dot : input.value.length);
      }),
    );
  }
}
