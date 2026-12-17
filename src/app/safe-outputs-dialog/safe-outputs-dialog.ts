import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { SafeOutputs, type SafeOutputItem, type SafeOutputKind } from "./safe-outputs";

const KINDS: Record<SafeOutputKind, string> = {
  create_issue: "Create issue",
  add_comment: "Add comment",
  add_labels: "Add labels",
  create_pull_request: "Open pull request",
};

/**
 * The preview of the safe outputs of a local gh-aw run (#2111): each item with its target and
 * content, approved or dropped on its own (there is no "approve all"), with its result after the
 * apply. A trusted workflow gets the same preview (ADR 0038).
 */
@Component({
  selector: "app-safe-outputs-dialog",
  imports: [DialogShell, HxButton, HxMessage, HxTag],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./safe-outputs-dialog.html",
  styleUrl: "./safe-outputs-dialog.css",
})
export class SafeOutputsDialog {
  protected readonly outputs = inject(SafeOutputs);

  protected kind(item: SafeOutputItem): string {
    return KINDS[item.kind];
  }

  /** Where the item writes: the repository, and the issue or pull request when it has one. */
  protected target(item: SafeOutputItem): string {
    const repository = item.repository ?? "no repository";
    return item.number === undefined ? repository : `${repository} #${item.number}`;
  }

  /** The file name of the workflow. */
  protected name(workflow: string): string {
    return workflow.split(/[\\/]/).pop() ?? workflow;
  }
}
