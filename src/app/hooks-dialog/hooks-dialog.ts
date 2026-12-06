import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { HooksOffer, agentName, stateTag } from "../core/hooks-offer";
import { Onboarding } from "../onboarding/onboarding";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { HooksInfo } from "./hooks-info";

/**
 * Offers to install the agent hooks of the poimen backend; lists the hook state of each account
 * (#1602), whose missing hooks the same click installs.
 */
@Component({
  selector: "app-hooks-dialog",
  imports: [HxButton, DialogShell, HooksInfo, HxMessage, HxTag],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./hooks-dialog.html",
  styleUrl: "./hooks-dialog.css",
})
export class HooksDialog {
  protected readonly offer = inject(HooksOffer);
  /** The setup dialog makes the first offer itself (ADR 0022). */
  protected readonly onboarding = inject(Onboarding);
  protected readonly name = agentName;
  protected readonly stateTag = stateTag;
}
