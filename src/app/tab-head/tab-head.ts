import { ChangeDetectionStrategy, Component, Input, inject } from "@angular/core";
import { HxButton, HxTag, HxTooltip } from "@gravionlabs/helix-ui";
import { portName, portTags, portUrl } from "../core/ports";
import { TauriBridge } from "../core/tauri";
import { keptWorktree } from "../core/kept-worktree";
import { paneKindLabel, paneModelTier } from "../core/pane-kind";
import { paneWarning, type Terminal } from "../core/snapshot";
import { stateText } from "../core/state-text";
import { Icon, type IconName } from "../ui/icon/icon";
import { ModelBars } from "../ui/model-bars/model-bars";

/**
 * The marks before the label of a terminal tab: the state, the kind and the read-only lock. A
 * working agent spins as on the space card (#1505); every other state is a dot.
 */
@Component({
  selector: "app-tab-head",
  imports: [Icon, HxButton, HxTag, HxTooltip, ModelBars],
  templateUrl: "./tab-head.html",
  // The marks stay flex items of the tab.
  styles: `
    :host {
      display: contents;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TabHead {
  // Decorator inputs: the component specs run without Angular's compiler transform for signal inputs.
  @Input({ required: true }) pane!: Terminal;
  @Input({ required: true }) icon!: IconName;
  @Input() readOnly = false;

  private readonly bridge = inject(TauriBridge);

  protected get ports() {
    return portTags([this.pane]);
  }

  protected portName = portName;

  protected openPort(port: number, event: Event): void {
    event.stopPropagation();
    void this.bridge.openUrl(portUrl(port));
  }

  protected get silent(): boolean {
    return this.pane.agent_silent_since !== undefined;
  }

  protected get warning(): boolean {
    return paneWarning(this.pane);
  }

  /** The state in words, as the space card says it. */
  protected get state(): string {
    const status = this.pane.agent_status;
    const text = stateText(status, { tone: this.pane.agent_tone }) ?? status;
    return `Status: ${text}${this.silent ? ", silent" : ""}`;
  }

  /** Why the finished worktree of this terminal stays (#1556). */
  protected get kept(): string | undefined {
    return keptWorktree(this.pane);
  }

  protected get tier() {
    return paneModelTier(this.pane);
  }

  protected get kind(): string {
    return paneKindLabel(this.pane, this.readOnly);
  }
}
