import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton, HxField, HxInput } from "@gravionlabs/helix-ui";
import { ScriptRuns } from "../core/script-runs";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * Asks for the declared inputs of an agent script before it starts (#1094, ADR 0019 "Inputs"):
 * one field per input with its description and default. A required input without a default must
 * have a value; Cancel and Escape start nothing.
 */
@Component({
  selector: "app-script-inputs-dialog",
  imports: [DialogShell, HxButton, HxField, HxInput],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./script-inputs-dialog.html",
  styleUrl: "./script-inputs-dialog.css",
})
export class ScriptInputsDialog {
  protected readonly runs = inject(ScriptRuns);

  protected type(name: string, event: Event): void {
    this.runs.edit(name, (event.target as HTMLInputElement).value);
  }
}
