import { ChangeDetectionStrategy, Component, inject, linkedSignal } from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import { NewSpaces } from "../core/new-space";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { delayedBusy } from "../ui/loading/delayed";

/** "New worktree space": a branch name and the base it starts from. */
@Component({
  selector: "app-worktree-dialog",
  imports: [DialogShell, HxButton, HxField, HxInput, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./worktree-dialog.html",
  styleUrl: "./space-dialog.css",
})
export class WorktreeDialog {
  protected readonly create = inject(NewSpaces);
  protected readonly slow = delayedBusy(() => this.create.busy());
  /** Both fields start over each time the dialog opens. */
  protected readonly branch = linkedSignal(() => (this.create.worktree(), ""));
  protected readonly base = linkedSignal(() => this.create.worktree()?.branch ?? "");

  protected type(field: "branch" | "base", event: Event): void {
    this[field].set((event.target as HTMLInputElement).value);
  }

  protected submit(): void {
    void this.create.createWorktree(this.branch(), this.base());
  }
}
