import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Output,
  computed,
  inject,
} from "@angular/core";
import { HxButton, HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { HooksOffer, agentName, installAction, stateTag } from "../core/hooks-offer";
import { HooksInfo } from "../hooks-dialog/hooks-info";

/**
 * Setup step `integrations`: the agent hooks and the `poimen mcp` entry, through the same
 * `HooksOffer` as the hooks dialog. "Not now" is the only way setup declines the offer.
 */
@Component({
  selector: "app-integrations-step",
  imports: [HxButton, HxMessage, HxTag, HooksInfo],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./integrations-step.html",
  styleUrl: "./step.css",
})
export class IntegrationsStep {
  protected readonly offer = inject(HooksOffer);
  /** "Not now" was said. */
  @Output() readonly declined = new EventEmitter<void>();

  /** The agents whose CLI is installed, with their states and the one action of each. */
  protected readonly rows = computed(() =>
    this.offer
      .statuses()
      .filter((s) => this.offer.cli().has(s.agent))
      .map((s) => ({
        agent: s.agent,
        name: agentName(s.agent),
        hooks: stateTag(s.state),
        mcp: stateTag(s.mcp),
        action: installAction(s),
      })),
  );
  protected readonly open = computed(() => this.rows().some((r) => r.action !== null));

  constructor() {
    void this.offer.refresh();
  }

  protected notNow(): void {
    this.offer.dismiss();
    this.declined.emit();
  }
}
