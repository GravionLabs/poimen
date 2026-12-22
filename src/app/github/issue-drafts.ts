import { signal } from "@angular/core";

/** The unsaved edit of one issue; a `null` text is not being edited. */
export interface IssueDraft {
  title: string | null;
  titleBase: string;
  body: string | null;
  /** The body the draft started from; a save is checked against it, even after a reload. */
  bodyBase: string;
  /** The body on GitHub when a save found it changed (Overwrite or Reload). */
  conflict: string | null;
}

const NONE: Readonly<IssueDraft> = {
  title: null,
  titleBase: "",
  body: null,
  bodyBase: "",
  conflict: null,
};

/** The title and description drafts, one per issue key (`owner/name#number`). */
export class IssueDrafts {
  private readonly all = signal<ReadonlyMap<string, IssueDraft>>(new Map());

  get(key: string | null): Readonly<IssueDraft> {
    return (key === null ? undefined : this.all().get(key.toLowerCase())) ?? NONE;
  }

  /** Whether a title or description edit differs from what it started from. */
  changed(key: string | null): boolean {
    const { title, titleBase, body, bodyBase } = this.get(key);
    return (title !== null && title !== titleBase) || (body !== null && body !== bodyBase);
  }

  /** Changes the draft of one issue; a draft that edits nothing is forgotten. */
  patch(key: string | null, change: Partial<IssueDraft>): void {
    if (key === null) return;
    const next = { ...this.get(key), ...change };
    const all = new Map(this.all());
    if (next.title === null && next.body === null) all.delete(key.toLowerCase());
    else all.set(key.toLowerCase(), next);
    this.all.set(all);
  }

  cancelTitle(key: string | null): void {
    this.patch(key, { title: null });
  }

  cancelBody(key: string | null): void {
    this.patch(key, { body: null, conflict: null });
  }

  /** `sent` is on GitHub now: the draft ends, unless more was typed while it was on the way. */
  titleSaved(key: string, sent: string): void {
    const { title, titleBase } = this.get(key);
    if (title === sent || title === titleBase) this.cancelTitle(key);
    else if (title !== null) this.patch(key, { titleBase: sent.trim() });
  }

  /** Like `titleSaved`; what was typed meanwhile is checked against the saved text. */
  bodySaved(key: string, sent: string): void {
    const { body, bodyBase } = this.get(key);
    if (body === sent || body === bodyBase) this.cancelBody(key);
    else if (body !== null) this.patch(key, { bodyBase: sent, conflict: null });
  }

  /**
   * The pane moves away from the issue. An untouched field is not kept: saving it later would
   * write an old text over a newer one. A conflict is read again by the next save.
   */
  leave(key: string | null): void {
    const { title, titleBase, body, bodyBase } = this.get(key);
    this.patch(key, {
      title: title === titleBase ? null : title,
      body: body === bodyBase ? null : body,
      conflict: null,
    });
  }
}
