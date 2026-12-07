import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { StartGate } from "../core/start-gate";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * An agent start at the start threshold of its account (ADR 0033, #1804): window, utilization and
 * reset time, and whether to start anyway. Cancel has the focus; Escape and the backdrop cancel.
 */
@Component({
  selector: "app-start-gate-dialog",
  imports: [DialogShell, HxButton],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./start-gate-dialog.html",
})
export class StartGateDialog {
  protected readonly gate = inject(StartGate);
}
