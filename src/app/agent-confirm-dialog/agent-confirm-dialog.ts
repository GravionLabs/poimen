import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { AgentGrantDialog } from "../agent-grant-dialog/agent-grant-dialog";
import { AgentConfirm } from "../core/agent-confirm";
import { ShownRequest } from "../core/shown-request";
import { holdsHiddenCharacters, visibleText } from "../core/visible-text";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { WorktreeRuleDialog } from "../worktree-rule-dialog/worktree-rule-dialog";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";

/**
 * An agent asks to write into another space (ADR 0012, #615): who asks, what and where. Allowing
 * is per call; closing the dialog or Escape declines.
 */
@Component({
  selector: "app-agent-confirm-dialog",
  imports: [AgentGrantDialog, DialogShell, HxButton, HxMessage, WorktreeRuleDialog],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./agent-confirm-dialog.html",
  styleUrl: "./agent-confirm-dialog.css",
})
export class AgentConfirmDialog {
  protected readonly confirm = inject(AgentConfirm);
  private readonly shown = new ShownRequest(this.confirm.current);
  /** Text an agent chose, with what the user would not see as escapes. */
  protected readonly visible = visibleText;
  protected readonly hidden = holdsHiddenCharacters;

  protected answer(id: string, approve: boolean): void {
    if (this.shown.settled()) void this.confirm.answer(id, approve);
  }
}
