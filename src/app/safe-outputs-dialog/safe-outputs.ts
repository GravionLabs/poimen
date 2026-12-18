import { Injectable, inject, signal } from "@angular/core";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";

/** gh-aw's tool name of a safe output (`SafeOutputKind` of `poimen-protocol`). */
export type SafeOutputKind = "create_issue" | "add_comment" | "add_labels" | "create_pull_request";

/** One item of a run as `scripts_safe_outputs_preview` shows it (`src-tauri/src/scripts_safe_outputs.rs`). */
export interface SafeOutputItem {
  id: number;
  kind: SafeOutputKind;
  repository?: string;
  number?: number;
  title?: string;
  body?: string;
  labels?: string[];
  branch?: string;
  diff?: string;
  /** Why the apply would refuse it (protected files, no target); `null` when it would not. */
  refused: string | null;
}

/** The preview of a local gh-aw run with safe outputs (#2111). */
export interface SafeOutputPreview {
  run: string;
  workflow: string;
  repository: string | null;
  number: number | null;
  /** What the local run did not have: no network firewall, no threat detection. */
  notice: string;
  /** The outputs of the workflow poimen does not apply. */
  unsupported: string[];
  /** A triggered run not approved within 7 days: nothing can be applied. */
  expired?: boolean;
  items: SafeOutputItem[];
}

/** The answer of `scripts_safe_output_apply`. */
interface Applied {
  url: string;
  note: string | null;
}

/** What the user did with an item in this preview; nothing of it is kept after the dialog. */
export type ItemState =
  | { state: "open" }
  | { state: "applying" }
  | { state: "applied"; url: string; note: string | null }
  | { state: "failed"; error: string }
  | { state: "dropped" };

/** The open preview with the directory the run ran in. */
export interface OpenPreview {
  preview: SafeOutputPreview;
  dir: string;
  states: Readonly<Record<number, ItemState>>;
}

/**
 * The preview of the safe outputs of a local gh-aw run (#2111, ADR 0038): opened when the run
 * ended with items. The user approves or drops each item on its own; only an approved one is
 * applied, by `scripts_safe_output_apply`, which reads the item from `poimen-server` again. The
 * result is shown on the item and is gone with the dialog; closing it writes nothing more.
 */
@Injectable({ providedIn: "root" })
export class SafeOutputs {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);

  private readonly _open = signal<OpenPreview | null>(null);
  /** The preview on screen; `null` when none. */
  readonly open = this._open.asReadonly();
  /** Previews of runs that ended while another was open, oldest first. */
  private readonly waiting: OpenPreview[] = [];

  /** Reads the items of `run` and shows them; a run without items shows nothing. */
  async show(run: string, dir: string): Promise<void> {
    // Asked for twice (a notification, then the Runs view): it is shown or waiting already.
    if ([this._open(), ...this.waiting].some((o) => o?.preview.run === run)) return;
    let preview: SafeOutputPreview;
    try {
      preview = await this.bridge.invoke<SafeOutputPreview>("scripts_safe_outputs_preview", {
        run,
      });
    } catch (err) {
      this.spaces.fail(`Safe outputs of ${run} could not be read: ${errorText(err)}`);
      return;
    }
    if (preview.expired) {
      this.spaces.notify("Safe outputs: the preview expired, nothing can be applied");
    }
    if (preview.items.length === 0) return;
    const states = Object.fromEntries(
      preview.items.map((i) => [i.id, { state: "open" } as ItemState]),
    );
    const next: OpenPreview = { preview, dir, states };
    if (this._open() === null) this._open.set(next);
    else this.waiting.push(next);
  }

  /** Applies the item `id`, which the user approved; a refused or finished item is left alone. */
  async approve(id: number): Promise<void> {
    const open = this._open();
    const item = open?.preview.items.find((i) => i.id === id);
    if (!open || !item || item.refused !== null) return;
    const state = open.states[id]?.state;
    if (state !== "open" && state !== "failed") return;
    this.set(open.preview.run, id, { state: "applying" });
    let next: ItemState;
    try {
      const applied = await this.bridge.invoke<Applied>("scripts_safe_output_apply", {
        run: open.preview.run,
        item: id,
        dir: open.dir,
      });
      next = { state: "applied", url: applied.url, note: applied.note };
    } catch (err) {
      next = { state: "failed", error: errorText(err) };
    }
    this.set(open.preview.run, id, next);
  }

  /** Drops the item `id`: it is not written, also not from a preview opened again. */
  async drop(id: number): Promise<void> {
    const open = this._open();
    const state = open?.states[id]?.state;
    if (!open || (state !== "open" && state !== "failed")) return;
    const { run } = open.preview;
    this.set(run, id, { state: "dropped" });
    try {
      await this.bridge.invoke("scripts_safe_output_drop", { run, item: id });
    } catch (err) {
      this.set(run, id, { state: "failed", error: errorText(err) });
    }
  }

  /** Opens the result of an applied item in the browser. */
  openUrl(url: string): void {
    void this.bridge.openUrl(url);
  }

  /** Closes the preview; the items not applied are not written. The next waiting one opens. */
  close(): void {
    this._open.set(this.waiting.shift() ?? null);
  }

  /** Sets the state of an item of `run`, if its preview is still the one on screen. */
  private set(run: string, id: number, state: ItemState): void {
    this._open.update((open) =>
      open && open.preview.run === run
        ? { ...open, states: { ...open.states, [id]: state } }
        : open,
    );
  }
}

function errorText(err: unknown): string {
  const reason = err && typeof err === "object" && "message" in err ? err.message : err;
  return String(reason);
}
