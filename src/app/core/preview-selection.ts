import { Injectable, signal } from "@angular/core";

/**
 * The text last selected in the source view of each file (#1094): what `{selection}` of an agent
 * script gets. The view reports it on every change of its selection, an empty one included, so a
 * file whose selection was cleared has none.
 */
@Injectable({ providedIn: "root" })
export class PreviewSelections {
  private readonly texts = signal<ReadonlyMap<string, string>>(new Map());

  /** The selected text of the file at `path`; `null` when nothing is selected. */
  of(path: string | null): string | null {
    return (path === null ? undefined : this.texts().get(path)) || null;
  }

  /** Remembers the selection of `path`. */
  set(path: string, text: string): void {
    if ((this.texts().get(path) ?? "") === text) return;
    const next = new Map(this.texts());
    if (text) next.set(path, text);
    else next.delete(path);
    this.texts.set(next);
  }
}
