import { ChangeDetectionStrategy, Component, Input, inject } from "@angular/core";
import { HxButton, HxTag, HxTooltip } from "@gravionlabs/helix-ui";
import { portName, portUrl, type PortTag } from "../../core/ports";
import { TauriBridge } from "../../core/tauri";

/**
 * The listening ports of a space or a terminal as information tags (#1376). A local port has an
 * open button for `http://localhost:<port>` in the system browser; a remote one says so and
 * opens nothing (forwarding is out of scope, #958).
 */
@Component({
  selector: "app-port-tags",
  imports: [HxButton, HxTag, HxTooltip],
  templateUrl: "./port-tags.html",
  styles: `
    :host {
      display: contents;
    }
    /* The tag is as tall as the chips of a space card (16 px) and its label has the font of the open button. */
    hx-tag {
      min-height: 0;
      height: 16px;
      padding: 0 calc(var(--h-space-1) * 1.5);
      line-height: 16px;
    }
    .port-label,
    .open-port {
      font-family: inherit;
      font-size: var(--h-font-size-xs);
    }
    .open-port {
      min-height: 0;
      height: 16px;
      padding: 0 var(--h-space-1);
      line-height: 16px;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PortTags {
  @Input({ required: true }) tags!: readonly PortTag[];
  /** Whether the open buttons are in the tab order. */
  @Input() tabbable = false;

  private readonly bridge = inject(TauriBridge);
  protected readonly name = portName;

  protected openPort(port: number, event: Event): void {
    event.stopPropagation();
    void this.bridge.openUrl(portUrl(port));
  }
}
