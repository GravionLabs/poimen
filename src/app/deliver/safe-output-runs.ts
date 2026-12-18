import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton, HxTag } from "@gravionlabs/helix-ui";
import { SafeOutputRuns as Waiting } from "../core/safe-output-runs";

/**
 * "Safe outputs" of the Runs view (#2200): the previews of triggered gh-aw runs that wait for
 * approval, and those that expired or were lost. Its list styles are in `src/styles.css`, with the scheduled
 * runs'.
 */
@Component({
  selector: "app-safe-output-runs",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [HxButton, HxTag],
  templateUrl: "./safe-output-runs.html",
})
export class SafeOutputRuns {
  protected readonly waiting = inject(Waiting);

  constructor() {
    void this.waiting.refresh();
  }
}
