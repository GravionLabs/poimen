import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton, HxTag, HxTooltip } from "@gravionlabs/helix-ui";
import { errorText, type GhError } from "../github/pulls";
import {
  CloudRuns,
  cloudCost,
  cloudDuration,
  createdLabel,
  type CloudRun,
  type CloudState,
} from "./cloud-runs";
import { Deliver } from "./deliver";
import { ageText } from "./deliver-status";

const SEVERITY: Record<CloudState, "success" | "danger" | "info" | "secondary"> = {
  queued: "info",
  running: "info",
  success: "success",
  failure: "danger",
  cancelled: "secondary",
  skipped: "secondary",
  other: "secondary",
};

/**
 * The cloud runs of the Runs view (ADR 0038): read-only. Its styles are in `src/styles.css`: a style file
 * breaks the specs that override `DeliverView`.
 */
@Component({
  selector: "app-cloud-runs-list",
  imports: [HxButton, HxTag, HxTooltip],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./cloud-runs-list.html",
})
export class CloudRunsList {
  protected readonly cloud = inject(CloudRuns);
  protected readonly deliver = inject(Deliver);
  protected readonly severity = SEVERITY;
  protected readonly cost = cloudCost;
  protected readonly createdLabel = createdLabel;

  protected duration(run: CloudRun): string {
    return cloudDuration(run, this.deliver.now());
  }

  protected started(run: CloudRun): string {
    return ageText(run.startedAt, this.deliver.now());
  }

  protected localTime(iso: string): string {
    return new Date(iso).toLocaleString();
  }

  protected failureText(failure: GhError): string {
    return errorText(failure);
  }
}
