import { Injectable, computed, inject, signal } from "@angular/core";
import { TauriBridge } from "../core/tauri";
import { Changes, type ChangedFile } from "./changes";
import { shortSha } from "./findings";

/** A reference of a step (`GuideRef` of `changes_guide.rs`, `docs/guide.md`). */
export interface GuideRef {
  file: string;
  line?: number;
  endLine?: number;
}

export interface GuideStep {
  title: string;
  text: string;
  refs: GuideRef[];
}

export interface GuideFile {
  version: number;
  sha: string;
  source: string;
  summary: string;
  steps: GuideStep[];
}

/** The answer of `changes_guide`. */
export type GuideResult =
  | { state: "none" }
  | { state: "ok"; head: string; stale: boolean; guide: GuideFile }
  | { state: "invalid"; error: string };

const NONE: GuideResult = { state: "none" };

/** A reference the keys can reach: its position in the guide and its file. */
export interface GuideStop {
  step: number;
  ref: number;
  file: string;
}

/** `file`, `file:12` or `file:12-40`. */
export function refLocation(ref: GuideRef): string {
  if (ref.line === undefined) return ref.file;
  return ref.endLine !== undefined && ref.endLine !== ref.line
    ? `${ref.file}:${ref.line}-${ref.endLine}`
    : `${ref.file}:${ref.line}`;
}

/** The changed files no reference of the guide names, in the order of the change list. */
export function unnamedFiles(files: readonly ChangedFile[], guide: GuideFile): ChangedFile[] {
  const named = new Set(guide.steps.flatMap((step) => step.refs.map((ref) => ref.file)));
  return files.filter((file) => !named.has(file.path));
}

/** The review guide of one worktree, read from `.agents/state/guide.json`. Provided per tab. */
@Injectable()
export class Guide {
  private readonly bridge = inject(TauriBridge);
  private readonly changes = inject(Changes);

  readonly dir = signal("");
  readonly result = signal<GuideResult>(NONE);

  /** The guide, also a stale one; null without a file or with an invalid one. */
  readonly file = computed(() => {
    const r = this.result();
    return r.state === "ok" ? r.guide : null;
  });
  readonly invalid = computed(() => {
    const r = this.result();
    return r.state === "invalid" ? r.error : null;
  });
  /** Which commit a stale guide is for, for the note. */
  readonly staleNote = computed(() => {
    const r = this.result();
    if (r.state !== "ok" || !r.stale) return null;
    return `This guide is for ${shortSha(r.guide.sha)}, but HEAD is ${shortSha(r.head)}.`;
  });

  /** The references that have a diff, in the order of the guide. */
  readonly stops = computed<GuideStop[]>(() => {
    const changed = new Set(this.changes.allFiles().map((f) => f.path));
    return (this.file()?.steps ?? []).flatMap((s, step) =>
      s.refs.flatMap((r, ref) => (changed.has(r.file) ? [{ step, ref, file: r.file }] : [])),
    );
  });

  private run = 0;

  /**
   * The stop after (`1`) or before (`-1`) the current reference, clamped at both ends; the first
   * one without a current reference.
   */
  move(delta: 1 | -1): GuideStop | null {
    const stops = this.stops();
    const at = this.changes.guideAt();
    if (!at) return stops[0] ?? null;
    // By order, not by identity: the current file may have left the change list since.
    const order = (s: GuideStop) => s.step - at.step || s.ref - at.ref;
    const next =
      delta > 0 ? stops.find((s) => order(s) > 0) : stops.filter((s) => order(s) < 0).at(-1);
    return next ?? (delta > 0 ? stops.at(-1) : stops[0]) ?? null;
  }

  follow(dir: string): void {
    this.dir.set(dir);
  }

  /** Reads the file again; a failed read counts as an invalid file, never as a failed diff. */
  async refresh(): Promise<void> {
    const dir = this.dir();
    if (!dir) return;
    const run = ++this.run;
    let result: GuideResult;
    try {
      result =
        (await this.bridge.invoke<GuideResult | undefined>("changes_guide", {
          dir,
        })) ?? NONE;
    } catch (error) {
      result = { state: "invalid", error: String(error) };
    }
    if (run !== this.run) return;
    // The current reference is a position in the guide: another guide starts over. What was read
    // is kept with the draft, so it also holds across a tab switch.
    const read = JSON.stringify(result);
    if (read !== this.changes.guideRead()) {
      this.changes.guideAt.set(null);
      this.changes.guideRead.set(read);
    }
    this.result.set(result);
  }
}
