import { ChangeDetectionStrategy, Component, inject, signal } from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import { WorktreeRuleAsks, type WorktreeRuleRequest } from "../core/worktree-rule";
import { ShownRequest } from "../core/shown-request";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * The first worktree start of an agent (ADR 0026, #1554): whether agents may start agents on new
 * worktrees without asking, with the limit to edit. The answer is saved; Cancel has the focus,
 * Escape and the backdrop answer no.
 */
@Component({
  selector: "app-worktree-rule-dialog",
  imports: [DialogShell, HxButton, HxField, HxInput, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./worktree-rule-dialog.html",
  styleUrl: "./worktree-rule-dialog.css",
})
export class WorktreeRuleDialog {
  protected readonly rules = inject(WorktreeRuleAsks);
  private readonly shown = new ShownRequest(this.rules.current);
  private readonly edit = signal<{ id: string; limit: number } | null>(null);

  protected limit(request: WorktreeRuleRequest): number {
    const edit = this.edit();
    return edit?.id === request.id ? edit.limit : request.limit;
  }

  /** Takes a whole number of at least 1; anything else keeps the last one. */
  protected setLimit(request: WorktreeRuleRequest, value: string): void {
    const limit = Math.floor(Number(value));
    if (!Number.isFinite(limit) || limit < 1) return;
    this.edit.set({ id: request.id, limit });
  }

  protected deny(request: WorktreeRuleRequest): void {
    if (this.shown.settled()) void this.rules.answer(request.id, false);
  }

  protected allow(request: WorktreeRuleRequest): void {
    if (this.shown.settled()) void this.rules.answer(request.id, true, this.limit(request));
  }
}
