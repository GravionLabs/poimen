import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  inject,
} from "@angular/core";
import { HxButton, HxList, HxListItem, HxListRow, HxListRowAction } from "@gravionlabs/helix-ui";
import { splitPath } from "./change-sections";
import { statusLetter, type ChangedFile } from "./changes";
import { Guide, refLocation, unnamedFiles, type GuideFile, type GuideStep } from "./guide";

/**
 * The review guide in place of the file list: summary, source, the steps with their references and
 * the changed files no reference names. A step can be marked as viewed (`Guide`). Every text of the guide is shown as written.
 */
@Component({
  selector: "app-guide-panel",
  imports: [HxButton, HxList, HxListRow, HxListRowAction, HxListItem],
  templateUrl: "./guide-panel.html",
  styles: `
    :host {
      display: block;
      flex: 1;
      min-height: 0;
      overflow: auto;
    }
    .intro,
    .text,
    .count,
    .heading {
      margin: 0;
      padding: var(--h-space-1) var(--h-space-2);
    }
    .summary,
    .text {
      white-space: pre-wrap;
      overflow-wrap: anywhere;
    }
    .intro p {
      margin: 0;
    }
    .source,
    .count,
    .remark {
      color: var(--h-text-muted-color);
    }
    .heading {
      font-size: var(--h-font-size-xs);
      border-top: 1px solid var(--h-content-border-color);
    }
    /* Helix lays a list item out as one line: a step is a column of rows and text. */
    .step {
      flex-direction: column;
      align-items: stretch;
    }
    .step .row {
      flex: none;
    }
    /* In a narrow list the button goes below the title, so it does not squeeze it. */
    .head {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: flex-end;
      gap: var(--h-space-1);
    }
    .step .head .row {
      flex: 1 1 13rem;
      min-width: 0;
    }
    /* Titles and paths wrap, so a line number is never cut off. */
    .wrap {
      white-space: normal;
      overflow-wrap: anywhere;
    }
    .ref {
      padding-left: var(--h-space-4);
      font-family: var(--font-mono);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class GuidePanel {
  protected readonly store = inject(Guide);

  // Decorator inputs: the specs run without Angular's compiler transform.
  @Input({ required: true }) guide!: GuideFile;
  /** Every changed file of the scope, whatever the class filter. */
  @Input({ required: true }) files: readonly ChangedFile[] = [];
  @Input() at: { step: number; ref: number } | null = null;
  /** A reference was chosen: its position and file. */
  @Output() readonly refOpened = new EventEmitter<{
    step: number;
    ref: number;
    file: string;
  }>();
  /** A file outside the guide was chosen. */
  @Output() readonly fileOpened = new EventEmitter<string>();

  protected readonly location = refLocation;
  protected readonly split = splitPath;
  protected readonly statusLetter = statusLetter;

  protected unnamed(): ChangedFile[] {
    return unnamedFiles(this.files, this.guide);
  }

  protected viewedCount(): number {
    return this.guide.steps.filter((step) => this.store.isViewed(step)).length;
  }

  protected changed(file: string): boolean {
    return this.files.some((f) => f.path === file);
  }

  protected openable(step: GuideStep): boolean {
    return step.refs.some((ref) => this.changed(ref.file));
  }

  protected openStep(step: number): void {
    const ref = this.guide.steps[step].refs.findIndex((r) => this.changed(r.file));
    if (ref >= 0) this.openRef(step, ref);
  }

  protected openRef(step: number, ref: number): void {
    this.refOpened.emit({
      step,
      ref,
      file: this.guide.steps[step].refs[ref].file,
    });
  }
}
