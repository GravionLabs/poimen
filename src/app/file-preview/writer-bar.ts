import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  inject,
} from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { changesDir, paneEditorPane } from "../core/editor-tabs";
import { rowName } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import type { DocumentSession } from "./document-session";

/** Why a view of a file is read-only: another view edits it (#1405). "Take over" moves that here. */
@Component({
  selector: "app-writer-bar",
  imports: [HxButton, HxMessage],
  templateUrl: "./writer-bar.html",
  styles: `
    :host {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-2);
      border-bottom: 1px solid var(--h-content-border-color);
      font-size: var(--h-font-size-xs);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class WriterBar {
  private readonly store = inject(SpacesStore);

  /** A decorator input: the specs run without the compiler transform. */
  @Input({ required: true }) session!: DocumentSession;
  @Output() readonly taken = new EventEmitter<void>();

  protected message(): string {
    const writer = this.session.elsewhere() ?? "";
    if (changesDir(writer) !== null) return "Edited in the Changes tab";
    const paneId = paneEditorPane(writer);
    if (paneId === null) return "Edited in the preview tab";
    const pane = this.store.panes().get(paneId);
    const tab = this.store.all().tabs.find((t) => t.tab_id === pane?.tab_id)?.label;
    return `Edited in ${pane ? rowName(pane, tab) : paneId} editor`;
  }

  protected takeOver(): void {
    this.session.claim();
    this.taken.emit();
  }
}
