import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton, HxCheckbox, HxField, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { CreatePullRequests } from "./pull-requests";

/** "Create pull requests" of a multi-repo Changes tab (#1439): one title and body for each repository. */
@Component({
  selector: "app-pull-requests-dialog",
  imports: [DialogShell, HxButton, HxCheckbox, HxField, HxInput, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./pull-requests-dialog.html",
  styles: `
    .spacer {
      flex: 1;
    }
    .targets {
      margin: 0 0 var(--h-space-2);
      padding-left: calc(var(--h-space-1) * 4.5);
    }
    .ref {
      font-family: var(--font-mono);
    }
  `,
})
export class PullRequestsDialog {
  protected readonly prs = inject(CreatePullRequests);
}
