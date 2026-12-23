import { Injectable, inject, signal } from "@angular/core";
import { SpaceActions } from "../core/space-actions";
import { TaskStarter, type ItemStart } from "../core/task-start";
import { TauriBridge, type Unlisten } from "../core/tauri";
import { toGhError, errorText } from "../task-dialog/task-picker";

/** The item a link names (`Target` of `item_link.rs`). */
export interface ItemTarget {
  /** `owner/name` on github.com. */
  repo: string;
  issue: number;
  pr: number | null;
}

/** What `item_preview` returns (`Preview` of `item_preview.rs`). */
export interface ItemPreview {
  repo: string;
  issue: { number: number; title: string; state: string; url: string };
  pull: { number: number; title: string; state: string; branch: string } | null;
  /** The comment of the handover; anyone can write one, so it is only shown, with its author. */
  reason: { author: string | null; text: string } | null;
  /** The clone, or the directory it is expected in. */
  dir: string;
  label: string;
  start: (ItemStart["start"] & { agent: string }) | null;
  /** Why "Open" is not offered; empty when it is. */
  problems: string[];
}

/** What the dialog shows. */
export type ItemView =
  /** The field for the link. */
  | { kind: "ask"; error: string | null }
  | { kind: "loading" }
  /** `target`: what "Try again" reads. */
  | { kind: "failed"; message: string; target: ItemTarget }
  | { kind: "ready"; preview: ItemPreview };

/**
 * Opens an item of a repository from a link (#2468): the text is parsed in Rust, the item is read
 * from GitHub and shown, and only `confirm` (the click on "Open") makes a worktree, a space and an
 * agent. A link that comes while the dialog is open changes nothing in it.
 */
@Injectable({ providedIn: "root" })
export class ItemOpener {
  private readonly bridge = inject(TauriBridge);
  private readonly starter = inject(TaskStarter);
  private readonly spaces = inject(SpaceActions);
  private readonly _view = signal<ItemView | null>(null);
  /** Counts the dialogs, so an answer for a closed one is dropped. */
  private run = 0;

  /** The open dialog; `null` when it is closed. */
  readonly view = this._view.asReadonly();

  /** "Open Item from Link…": the dialog with the field for the link. */
  ask(): void {
    if (this.free()) this.show({ kind: "ask", error: null });
  }

  /** The link typed in the field; a refused one keeps the field with the reason. */
  async submit(text: string): Promise<void> {
    if (this._view()?.kind !== "ask") return;
    const run = this.run;
    try {
      const target = await this.parse(text);
      if (run === this.run && this._view()?.kind === "ask") await this.load(target);
    } catch (err) {
      if (run === this.run) this._view.set({ kind: "ask", error: String(err) });
    }
  }

  /**
   * Opens the links the system hands to the app (`deep_link.rs`), first the one that started it.
   * The event only says that a link waits; the backend gives each one once.
   */
  async receive(): Promise<Unlisten> {
    const stop = await this.bridge.listen("item-link", () => void this.take());
    void this.take();
    return stop;
  }

  private async take(): Promise<void> {
    const text = await this.bridge.invoke<string | null>("item_link_take").catch(() => null);
    if (text) await this.openText(text);
  }

  /** A link that came from outside; a refused one is only a notice with the reason. */
  async openText(text: string): Promise<void> {
    if (!this.free()) return;
    let target: ItemTarget;
    try {
      target = await this.parse(text);
    } catch (err) {
      this.spaces.fail(`Link not opened: ${String(err)}`);
      return;
    }
    // Asked again: a dialog can have opened meanwhile.
    if (this.free()) await this.load(target);
  }

  /** Reads the item again after a failed answer of GitHub. */
  async retry(): Promise<void> {
    const view = this._view();
    if (view?.kind === "failed") await this.load(view.target);
  }

  cancel(): void {
    this.run++;
    this._view.set(null);
  }

  /** The click on "Open". */
  async confirm(): Promise<void> {
    const view = this._view();
    if (view?.kind !== "ready") return;
    const { dir, label, issue, pull, start, problems } = view.preview;
    if (!start || problems.length > 0) return;
    this.cancel();
    await this.starter.openItem({ dir, label, issue, pull, start });
  }

  private parse(text: string): Promise<ItemTarget> {
    return this.bridge.invoke<ItemTarget>("item_link_parse", { text });
  }

  private async load(target: ItemTarget): Promise<void> {
    const run = this.show({ kind: "loading" });
    let view: ItemView;
    try {
      view = {
        kind: "ready",
        preview: await this.bridge.invoke<ItemPreview>("item_preview", { target }),
      };
    } catch (err) {
      view = { kind: "failed", message: errorText(toGhError(err)), target };
    }
    if (run === this.run) this._view.set(view);
  }

  private show(view: ItemView): number {
    this._view.set(view);
    return ++this.run;
  }

  private free(): boolean {
    if (this._view() === null) return true;
    this.spaces.notify("An item from a link is already open. Close it first.");
    return false;
  }
}
