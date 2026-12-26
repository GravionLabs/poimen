import { ChangeDetectionStrategy, Component, Input, inject } from "@angular/core";
import { HxTooltip } from "@gravionlabs/helix-ui";
import { PullWatch, watchMarkText, type PullWatchInfo } from "../../core/pull-watch";
import { Icon } from "../icon/icon";

/**
 * The mark of a watched pull request (#2583) on a space header (`spaceId`) or a terminal tab
 * (`terminalId`); nothing without a watch. The icon and the text change when the watch ended.
 */
@Component({
  selector: "app-pull-watch-mark",
  imports: [Icon, HxTooltip],
  template: `@if (watch; as w) {
    <app-icon
      [name]="w.ended ? 'eyeOff' : 'eye'"
      [size]="12"
      [label]="text(w)"
      [hx-tooltip]="text(w)"
    />
  }`,
  styles: `
    :host {
      display: inline-flex;
      flex: none;
      align-self: center;
      color: var(--h-text-muted-color);
    }
    :host:empty {
      display: none;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PullWatchMark {
  private readonly pullWatch = inject(PullWatch);
  // Decorator inputs: the component specs run without Angular's compiler transform for signal inputs.
  @Input() spaceId?: string;
  @Input() terminalId?: string;

  protected get watch(): PullWatchInfo | undefined {
    if (this.spaceId !== undefined) return this.pullWatch.watches().get(this.spaceId);
    return this.terminalId === undefined ? undefined : this.pullWatch.ofTerminal(this.terminalId);
  }

  protected text(watch: PullWatchInfo): string {
    return watchMarkText(watch);
  }
}
