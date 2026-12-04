import { ChangeDetectionStrategy, Component, Input } from "@angular/core";
import { HxTooltip } from "@gravionlabs/helix-ui";
import { portTags, type PortTag } from "../core/ports";
import { keptWorktree } from "../core/kept-worktree";
import { paneKindLabel, paneModelTier } from "../core/pane-kind";
import { paneWarning, type Terminal } from "../core/snapshot";
import { stateText } from "../core/state-text";
import { Icon, type IconName } from "../ui/icon/icon";
import { ModelBars } from "../ui/model-bars/model-bars";
import { PortTags } from "../ui/port-tags/port-tags";

/**
 * The marks before the label of a terminal tab: the state, the kind and the read-only lock. A
 * working agent spins as on the space card (#1505); every other state is a dot.
 */
@Component({
  selector: "app-tab-head",
  imports: [Icon, HxTooltip, ModelBars, PortTags],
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

  private shown: { key: string; tags: PortTag[] } = { key: "", tags: [] };

  /** The ports of the pane; the same array while they are unchanged, for the bound input. */
  protected get ports(): PortTag[] {
    const tags = portTags([this.pane]);
    const key = JSON.stringify(tags);
    if (key !== this.shown.key) this.shown = { key, tags };
    return this.shown.tags;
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
