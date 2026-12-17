import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { HxButton, HxTag, HxTooltip } from "@gravionlabs/helix-ui";
import { GhAwCloud } from "../core/gh-aw-cloud";
import { errorText, type GhError } from "../github/pulls";
import {
  CloudRuns,
  cloudCost,
  cloudDuration,
  createdLabel,
  type CloudRepo,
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
 * The cloud runs of the Runs view (ADR 0038), with "Cancel run" (#1892). Its styles are inline: a style file breaks the
 * specs that override `DeliverView`, and `src/styles.css` counts against the first bundle.
 */
@Component({
  selector: "app-cloud-runs-list",
  imports: [HxButton, HxTag, HxTooltip],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./cloud-runs-list.html",
  styles: `
    :host {
      display: block;
    }
    section {
      margin-top: var(--h-space-5);
    }
    h2 {
      display: flex;
      align-items: baseline;
      gap: var(--h-space-2);
      margin: 0;
      font-size: var(--h-font-size-sm);
      text-transform: uppercase;
      letter-spacing: 0.04em;
      color: var(--h-text-muted-color);
    }
    ul {
      list-style: none;
      margin: 0;
      padding: 0;
    }
    li {
      padding: var(--h-space-1) 0;
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .row {
      display: flex;
      flex-wrap: wrap;
      align-items: baseline;
      gap: var(--h-space-2);
      font-size: var(--h-font-size-sm);
    }
    .hint {
      font-size: var(--h-font-size-xs);
      color: var(--h-text-muted-color);
    }
    h3,
    pre {
      font-family: monospace;
      font-size: var(--h-font-size-xs);
    }
    h3 {
      margin: var(--h-space-3) 0 var(--h-space-1);
    }
    pre {
      margin: var(--h-space-1) 0;
      padding: var(--h-space-2);
      white-space: pre-wrap;
      border: 1px solid var(--h-content-border-color);
      border-radius: 6px;
    }
  `,
})
export class CloudRunsList {
  protected readonly cloud = inject(CloudRuns);
  protected readonly deliver = inject(Deliver);
  protected readonly severity = SEVERITY;
  protected readonly cost = cloudCost;
  protected readonly createdLabel = createdLabel;

  private readonly actions = inject(GhAwCloud);

  protected cancel(repo: CloudRepo, run: CloudRun): void {
    this.actions.cancelRun(repo, run);
  }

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
