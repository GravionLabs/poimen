import { Injectable, computed, inject, signal } from "@angular/core";
import { TauriBridge } from "../core/tauri";
import { Changes, type ChangedFile } from "./changes";
import { shortSha } from "./findings";
import { GuideViewed, type Fingerprints } from "./guide-viewed";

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
  | {
      state: "ok";
      head: string;
      stale: boolean;
      guide: GuideFile;
      /** Of each referenced file that exists. */
      fingerprints?: Record<string, string>;
    }
  | { state: "invalid"; error: string };

const NONE: GuideResult = { state: "none" };

/** `file`, `file:12` or `file:12-40`. */
export function refLocation(ref: GuideRef): string {
  if (ref.line === undefined) return ref.file;
  return ref.endLine !== undefined && ref.endLine !== ref.line
    ? `${ref.file}:${ref.line}-${ref.endLine}`
    : `${ref.file}:${ref.line}`;
}

/** The changed files no reference of the guide names, in the order of the change list. */
export function unnamedFiles(
  files: readonly ChangedFile[],
  guide: GuideFile,
): ChangedFile[] {
  const named = new Set(
    guide.steps.flatMap((step) => step.refs.map((ref) => ref.file)),
  );
  return files.filter((file) => !named.has(file.path));
}

/** The review guide of one worktree, read from `.agents/state/guide.json`. Provided per tab. */
@Injectable()
export class Guide {
  private readonly bridge = inject(TauriBridge);
  private readonly changes = inject(Changes);
  private readonly viewed = inject(GuideViewed);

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

  private run = 0;

  follow(dir: string): void {
    this.dir.set(dir);
  }

  isViewed(step: GuideStep): boolean {
    return this.viewed.has(this.dir(), step);
  }

  /** Marks the step as viewed, or removes the mark. */
  toggleViewed(step: GuideStep): void {
    const r = this.result();
    if (r.state !== "ok") return;
    const prints: Fingerprints = r.fingerprints ?? {};
    this.viewed.toggle(this.dir(), step, prints);
  }

  /** Reads the file again; a failed read counts as an invalid file, never as a failed diff. */
  async refresh(): Promise<void> {
    const dir = this.dir();
    if (!dir) return;
    const run = ++this.run;
    let answer: GuideResult | undefined;
    try {
      answer = await this.bridge.invoke<GuideResult | undefined>(
        "changes_guide",
        { dir },
      );
    } catch (error) {
      answer = { state: "invalid", error: String(error) };
    }
    if (run !== this.run) return;
    // Only what the backend said drops a mark: an invalid file and a failed read keep them all.
    if (answer?.state === "ok")
      this.viewed.prune(dir, answer.guide, answer.fingerprints ?? {});
    else if (answer?.state === "none") this.viewed.clear(dir);
    const result = answer ?? NONE;
    // The current reference is a position in the guide: another guide starts over. What was read
    // is kept with the draft, so it also holds across a tab switch.
    // An edited file is not another guide.
    const read = JSON.stringify(
      result.state === "ok" ? { ...result, fingerprints: undefined } : result,
    );
    if (read !== this.changes.guideRead()) {
      this.changes.guideAt.set(null);
      this.changes.guideRead.set(read);
    }
    this.result.set(result);
  }
}
