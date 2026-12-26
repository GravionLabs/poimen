import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  inject,
} from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { TauriBridge } from "../core/tauri";
import { ageText } from "../github/pull-badges";
import { isGithubUrl } from "../github/pulls";
import { threadLocation, type ReviewThread, type ThreadState } from "./review-threads";

/**
 * "Other review threads": the unresolved threads of the branch's pull request that do not show in
 * the diff. Writes nothing to GitHub.
 * The text is another person's: it is interpolated as plain text, so it loads no image and follows no link.
 */
@Component({
  selector: "app-review-threads-panel",
  imports: [HxButton],
  templateUrl: "./review-threads-panel.html",
  styles: `
    :host {
      display: block;
      max-height: 30%;
      overflow: auto;
      padding: var(--h-space-1) var(--h-space-3);
      border-top: 1px solid var(--h-content-border-color);
    }
    .count,
    .where,
    .age,
    .more {
      color: var(--h-text-muted-color);
    }
    .where {
      font-family: var(--font-mono);
    }
    ul {
      list-style: none;
      margin: var(--h-space-1) 0;
      padding: 0;
    }
    li {
      display: flex;
      align-items: baseline;
      gap: var(--h-space-2);
      padding: var(--h-space-1) 0;
    }
    .thread {
      flex: 1;
      min-width: 0;
      display: flex;
      flex-direction: column;
      gap: var(--h-space-1);
    }
    .text {
      margin: 0;
      white-space: pre-wrap;
      overflow-wrap: anywhere;
    }
    .more {
      margin: 0;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ReviewThreadsPanel {
  private readonly bridge = inject(TauriBridge);
  // Decorator inputs: the specs run without Angular's compiler transform.
  @Input({ required: true }) items: readonly ReviewThread[] = [];
  @Input({ required: true }) number: number | null = null;
  @Input() more = false;
  /** The state of each thread that has a comment, by thread id. */
  @Input() states: ReadonlyMap<string, ThreadState> = new Map();
  @Output() readonly sendThread = new EventEmitter<ReviewThread>();

  protected readonly location = threadLocation;

  protected age(createdAt: string): string {
    return ageText(createdAt, Date.now());
  }

  /** The URL of the first comment, when it is one the app may open. */
  protected url(thread: ReviewThread): string | null {
    const url = thread.comments[0]?.url ?? "";
    return isGithubUrl(url) ? url : null;
  }

  protected openOnGithub(url: string): void {
    void this.bridge.openUrl(url);
  }
}
