import { ChangeDetectionStrategy, Component, Input } from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import type { DocumentSession } from "./document-session";

/**
 * What stands between a buffer and its file (#1337): a change on disk with Reload, Keep mine and
 * Compare, and why the last save failed.
 */
@Component({
  selector: "app-conflict-bar",
  imports: [HxButton, HxMessage],
  templateUrl: "./conflict-bar.html",
  styles: `
    .conflict {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-2);
      border-bottom: 1px solid var(--h-content-border-color);
      font-size: var(--h-font-size-xs);
    }
    .spacer {
      flex: 1;
    }
    .save-error {
      display: block;
      margin: var(--h-space-1) var(--h-space-2);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ConflictBar {
  /** A decorator input: the specs run without the compiler transform. */
  @Input({ required: true }) session!: DocumentSession;
  /** `false` where there is no view of the disk version to compare with (the diff). */
  @Input() comparable = true;

  protected message(): string | null {
    const conflict = this.session.doc()?.conflict;
    switch (conflict?.kind) {
      case "changed":
        return "The file changed on disk. Your changes are not saved.";
      case "deleted":
        return "The file was deleted. Your changes are not saved.";
      case "unreadable":
        return `${conflict.reason} Your changes are not saved.`;
      default:
        return null;
    }
  }
}
