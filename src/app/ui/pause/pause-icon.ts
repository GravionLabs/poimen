import { ChangeDetectionStrategy, Component, Input, inject } from "@angular/core";
import { HxTooltip } from "@gravionlabs/helix-ui";
import { ClaudeLimits, type PausedPane } from "../../core/claude-limits";
import { Icon } from "../icon/icon";

/** The mark of a paused agent in a tab, a sidebar row and a space header (#1512). */
@Component({
  selector: "app-pause-icon",
  imports: [Icon, HxTooltip],
  templateUrl: "./pause-icon.html",
  styles: `
    :host {
      display: inline-flex;
      flex: none;
      align-self: center;
      color: var(--status-blocked);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PauseIcon {
  private readonly limits = inject(ClaudeLimits);
  // Decorator input: the component specs run without Angular's compiler transform for signal inputs.
  @Input({ required: true }) pane!: PausedPane;

  protected get text(): string {
    return this.limits.pausedText(this.pane) ?? "";
  }
}
