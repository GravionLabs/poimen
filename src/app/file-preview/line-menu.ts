import { computed, signal } from "@angular/core";
import { EditorView, lineNumbers } from "@codemirror/view";
import type { EditorState, Extension } from "@codemirror/state";
import { selectionRange } from "../changes/comment-extension";
import { copyText } from "../sidebar/card-menu";
import type { SpaceActions } from "../core/space-actions";
import {
  lineMenuGroups,
  pathAtLines,
  remoteLink,
  type RemoteLink,
  type RemoteSource,
  type RemoteSources,
} from "./remote-url";

export interface LineRange {
  start: number;
  end: number;
}

/**
 * A context menu on a line number reports through `menu`: the range of the selection when the
 * line is inside it, else the line alone (#1325).
 */
export function lineMenuExtension(menu: (at: { x: number; y: number }, range: LineRange) => void) {
  return lineNumbers({
    domEventHandlers: {
      contextmenu(view: EditorView, block, event) {
        const line = view.state.doc.lineAt(block.from).number;
        const selected = selectionRange(view.state);
        const range = selected && line >= selected.start && line <= selected.end ? selected : null;
        const { clientX: x, clientY: y } = event as MouseEvent;
        event.preventDefault();
        menu({ x, y }, { start: range?.start ?? line, end: range?.end ?? line });
        return true;
      },
    },
  }) satisfies Extension;
}

/** The state of the menu on a line number of one editor: where it is, what it copies. */
export class LineMenu {
  readonly at = signal<{ x: number; y: number } | null>(null);
  private readonly range = signal<LineRange | null>(null);
  private readonly source = signal<RemoteSource | null>(null);
  private readonly lines = signal<readonly string[]>([]);
  private generation = 0;

  constructor(
    private readonly where: () => {
      dir: string | null;
      path: string;
      relative: string;
    },
    private readonly doc: () => EditorState | null,
    private readonly sources: RemoteSources,
    private readonly toast: Pick<SpaceActions, "notify" | "fail">,
  ) {}

  private readonly remote = computed<RemoteLink>(() => {
    const range = this.range();
    if (!range) return { reason: "" };
    return remoteLink(this.source(), this.lines(), range.start, range.end);
  });
  readonly groups = computed(() => lineMenuGroups(!!this.where().dir, this.remote()));

  open(at: { x: number; y: number }, range: LineRange): void {
    const generation = ++this.generation;
    const { dir, relative } = this.where();
    const doc = this.doc()?.doc;
    this.range.set(range);
    this.source.set(null);
    this.lines.set(doc ? doc.toString().split("\n") : []);
    this.at.set(at);
    if (dir) {
      void this.sources.read(dir, relative).then((source) => {
        if (generation === this.generation) this.source.set(source);
      });
    }
  }

  close(): void {
    this.generation++;
    this.at.set(null);
  }

  pick(id: string): void {
    const range = this.range();
    const remote = this.remote();
    const { path, relative } = this.where();
    this.close();
    if (!range) return;
    if (id === "path") copyText(pathAtLines(path, range.start, range.end), this.toast);
    else if (id === "relative") copyText(pathAtLines(relative, range.start, range.end), this.toast);
    else if (id === "remote" && "url" in remote) copyText(remote.url, this.toast);
  }
}
