import { Injectable, computed, inject, signal } from "@angular/core";
import { TauriBridge } from "../core/tauri";
import type { LineComment } from "../core/ui-state";
import { errorText, ghErrorOf } from "../github/pulls";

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
  | { state: "ok"; number: number; more: boolean; threads: ReviewThread[] };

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
