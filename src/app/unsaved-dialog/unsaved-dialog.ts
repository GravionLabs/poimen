import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { UnsavedChanges } from "../core/unsaved-changes";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/** Save, Discard or Cancel before a dirty tab or the app closes (#1337). */
@Component({
  selector: "app-unsaved-dialog",
  imports: [DialogShell, HxButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./unsaved-dialog.html",
  styles: `
    .files {
      margin: 0 0 var(--h-space-3);
      padding-left: var(--h-space-4);
      overflow-wrap: anywhere;
    }
  `,
})
export class UnsavedDialog {
  protected readonly unsaved = inject(UnsavedChanges);
}
