import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { GhAwCloud } from "../core/gh-aw-cloud";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * The confirmation before a gh-aw workflow is run, tried or cancelled on GitHub (#1892): it says
 * what is written and that it may cost money. Cancel has the focus; Escape writes nothing.
 */
@Component({
  selector: "app-gh-aw-cloud-dialog",
  imports: [DialogShell, HxButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./gh-aw-cloud-dialog.html",
})
export class GhAwCloudDialog {
  protected readonly cloud = inject(GhAwCloud);
}
