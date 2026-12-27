import { Injectable, computed, inject, signal } from "@angular/core";
import { TauriBridge } from "../core/tauri";
import type { LineComment } from "../core/ui-state";
import { errorText, ghErrorOf } from "../github/pulls";
import { shortSha } from "./findings";

/** `ThreadComment` of `src-tauri/src/review_threads.rs`. */
export interface ThreadComment {
  /** `null` for a deleted account. */
  author: string | null;
  body: string;
  createdAt: string;
  url: string;
}

/** `ReviewThread` of `src-tauri/src/review_threads.rs`. */
export interface ReviewThread {
  id: string;
  path: string;
  line: number | null;
  startLine: number | null;
  originalLine: number | null;
  side: "left" | "right";
  outdated: boolean;
  /** The code the thread was written on; may be empty. */
  quote: string;
  comments: ThreadComment[];
}

/** `ThreadsResult` of `src-tauri/src/review_threads.rs`. */
export type ThreadsResult =
  | { state: "none" }
  | {
      state: "ok";
      number: number;
      /** The head commit of the pull request on GitHub. */
      prHead: string;
      /** The local `HEAD`; empty when it cannot be read. */
      head: string;
      /** `head` is not the commit `prHead`. */
      stale: boolean;
      more: boolean;
      threads: ReviewThread[];
    };

const NONE: ThreadsResult = { state: "none" };

/**
 * `path:line`, `path:start-end`, with ` (removed lines)` for the left side;
 * `path:originalLine (outdated)` for an outdated thread; the path alone without a line.
 */
export function threadLocation(t: ReviewThread): string {
  if (t.outdated && t.originalLine !== null) return `${t.path}:${t.originalLine} (outdated)`;
  if (t.outdated || t.line === null) return t.path;
  const range =
    t.startLine !== null && t.startLine !== t.line ? `${t.startLine}-${t.line}` : `${t.line}`;
  return `${t.path}:${range}${t.side === "left" ? " (removed lines)" : ""}`;
}

export interface MappedThreads {
  /** Threads that show below their line, by file path. */
  located: Map<string, ReviewThread[]>;
  /** Everything else, in the order of the input. */
  other: ReviewThread[];
}

/**
 * Maps threads onto the diff, like `mapFindings`: `lines` is what `lineCounts` returns. Outdated
 * threads, threads on removed lines or without a line, and threads whose file or line is not there
 * are "other".
 */
export function mapThreads(
  threads: readonly ReviewThread[],
  lines: ReadonlyMap<string, number | undefined>,
): MappedThreads {
  const located = new Map<string, ReviewThread[]>();
  const other: ReviewThread[] = [];
  for (const t of threads) {
    const count = lines.get(t.path);
    // A deleted file has the count 0; an unknown count is `undefined`.
    const placed =
      !t.outdated &&
      t.side === "right" &&
      t.line !== null &&
      lines.has(t.path) &&
      (count === undefined || t.line <= count);
    if (!placed) {
      other.push(t);
      continue;
    }
    const list = located.get(t.path) ?? [];
    list.push(t);
    located.set(t.path, list);
  }
  return { located, other };
}

/** Whether the comment of a thread waits to be sent or was sent. */
export type ThreadState = "pending" | "sent";

/**
 * Text of another person without what a terminal reads as a key press: line ends become `\n`, other
 * control characters except `\n` and `\t` are removed.
 */
function plain(text: string): string {
  return text.replace(/\r\n?/g, "\n").replace(/[^\P{Cc}\n\t]/gu, "");
}

/** The pending comment of a thread, the counterpart of `findingComment`. */
export function threadComment(t: ReviewThread): Omit<LineComment, "id"> {
  // An outdated thread and one without a line name the file only (0 to 0).
  const end = t.outdated || t.line === null ? 0 : t.line;
  // A range that started on the other side can start above its end; such a comment would not be
  // read back from storage.
  const start = end === 0 ? 0 : Math.min(t.startLine ?? end, end);
  return {
    path: t.path,
    side: t.side === "left" ? "old" : "new",
    start,
    end,
    quote: plain(t.quote),
    thread: t.id,
    text: t.comments
      .map((c) => `@${c.author ?? "ghost"} (${c.createdAt.slice(0, 10)}):\n${plain(c.body)}`)
      .join("\n\n"),
  };
}

/** The unresolved review threads of the pull request of one directory. Provided per Changes tab. */
@Injectable()
export class ReviewThreads {
  private readonly bridge = inject(TauriBridge);

  readonly result = signal<ThreadsResult>(NONE);
  /** The note of a failed read. */
  readonly error = signal<string | null>(null);

  private readonly ok = computed(() => {
    const r = this.result();
    return r.state === "ok" ? r : null;
  });
  readonly all = computed(() => this.ok()?.threads ?? []);
  readonly number = computed(() => this.ok()?.number ?? null);
  readonly more = computed(() => this.ok()?.more ?? false);
  /** Why the lines of the threads may be off, for the note. */
  readonly staleNote = computed(() => {
    const r = this.ok();
    if (!r?.stale) return null;
    return `These review threads are for ${shortSha(r.prHead)}, but HEAD is ${shortSha(r.head)}: their lines may have moved.`;
  });

  private run = 0;
  private shown = "";

  /**
   * Reads the threads of pull request `number` of `dir`; `null` means no pull request and makes no
   * call. A failed read leaves no threads and a note, never a rejected promise.
   */
  async refresh(dir: string, number: number | null): Promise<void> {
    const run = ++this.run;
    // The threads of another directory or pull request never stay while the new ones are read.
    const key = `${dir}\n${number}`;
    if (key !== this.shown || number === null) {
      this.shown = key;
      this.result.set(NONE);
      this.error.set(null);
    }
    if (number === null) return;
    let result: ThreadsResult = NONE;
    let error: string | null = null;
    try {
      result =
        (await this.bridge.invoke<ThreadsResult | undefined>("changes_review_threads", {
          dir,
          number,
        })) ?? NONE;
    } catch (failure) {
      const cause = ghErrorOf(failure);
      const text = typeof cause === "string" ? cause : errorText(cause);
      error = `Review threads of #${number} could not be read: ${text}`;
    }
    if (run !== this.run) return;
    this.result.set(result);
    this.error.set(error);
  }
}
