import { ChangeDetectionStrategy, Component, Input, inject, signal } from "@angular/core";
import { HxButton, HxTooltip } from "@gravionlabs/helix-ui";
import { ClaudeLimits, type PausedPane } from "../../core/claude-limits";
import { SpaceActions } from "../../core/space-actions";

/** The banner of a paused terminal (#1512): why, until when, and Continue to release it early. */
@Component({
  selector: "app-pause-banner",
  imports: [HxButton, HxTooltip],
  templateUrl: "./pause-banner.html",
  styles: `
    .view-banner {
      display: flex;
      gap: var(--h-space-2);
      align-items: center;
      padding: calc(var(--h-space-1) * 1.5) calc(var(--h-space-1) * 2.5);
      background: color-mix(in srgb, var(--status-blocked) 16%, transparent);
      font-size: var(--h-font-size-xs);
    }

    .view-banner span {
      flex: 1;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PauseBanner {
  private readonly limits = inject(ClaudeLimits);
  private readonly actions = inject(SpaceActions);
  // Decorator input: the component specs run without Angular's compiler transform for signal inputs.
  @Input({ required: true }) pane!: PausedPane & { terminal_id: string };
  protected readonly busy = signal(false);

  protected get text(): string {
    return this.limits.pausedText(this.pane) ?? "";
  }

  protected async release(): Promise<void> {
    this.busy.set(true);
    try {
      await this.limits.release(this.pane.terminal_id);
    } catch (e) {
      this.busy.set(false);
      this.actions.fail(`The agent could not be continued: ${String(e)}`);
    }
  }
}
