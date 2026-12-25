import { Injectable, inject, signal } from "@angular/core";
import { UI_STORAGE } from "../core/ui-state";
import type { GuideFile, GuideStep } from "./guide";

export const GUIDE_VIEWED_KEY = "poimen.guide-viewed";

/** The fingerprint of each file, by its path (`fingerprints` of `changes_guide`). */
export type Fingerprints = Readonly<Record<string, string>>;

/** The marks of one worktree: the fingerprints of a viewed step's files, by `stepKey`. */
type Marks = Record<string, Fingerprints>;

/** The stored value: the marks by worktree directory. */
type Stored = Record<string, Marks>;

/** The distinct files of a step, sorted. */
function stepFiles(step: GuideStep): string[] {
  return [...new Set(step.refs.map((ref) => ref.file))].sort();
}

/** What a mark belongs to: the title and the files of a step, so it outlives a rewritten guide. */
export function stepKey(step: GuideStep): string {
  return [step.title, ...stepFiles(step)].join("\n");
}

/** A file without a fingerprint (it does not exist) has the empty string. */
function fingerprintOf(prints: Fingerprints, file: string): string {
  return Object.hasOwn(prints, file) ? prints[file] : "";
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isRecordOf<T>(
  value: unknown,
  entry: (value: unknown) => value is T,
): value is Record<string, T> {
  return isRecord(value) && Object.values(value).every(entry);
}

const isText = (value: unknown): value is string => typeof value === "string";
const isPrints = (value: unknown): value is Fingerprints =>
  isRecordOf(value, isText);
const isMarks = (value: unknown): value is Marks => isRecordOf(value, isPrints);

/**
 * Which steps of a review guide were viewed, per worktree directory. UI state of this machine
 * (local storage, like `UiState`), read once; a change that cannot be written holds until the app
 * quits.
 */
@Injectable({ providedIn: "root" })
export class GuideViewed {
  private readonly storage = inject(UI_STORAGE);
  private readonly stored = signal<Stored>(this.read());

  has(dir: string, step: GuideStep): boolean {
    return Object.hasOwn(this.marks(dir), stepKey(step));
  }

  /** Marks the step with the fingerprints its files have now, or removes its mark. */
  toggle(dir: string, step: GuideStep, prints: Fingerprints): void {
    const marks = { ...this.marks(dir) };
    const key = stepKey(step);
    if (Object.hasOwn(marks, key)) delete marks[key];
    else {
      marks[key] = Object.fromEntries(
        stepFiles(step).map((file) => [file, fingerprintOf(prints, file)]),
      );
    }
    this.save(dir, marks);
  }

  /** Drops the marks whose step is not in the guide or has a file with another fingerprint. */
  prune(dir: string, guide: GuideFile, prints: Fingerprints): void {
    const marks = this.marks(dir);
    const kept = guide.steps.flatMap((step) => {
      const key = stepKey(step);
      if (!Object.hasOwn(marks, key)) return [];
      const same = stepFiles(step).every(
        (file) =>
          fingerprintOf(marks[key], file) === fingerprintOf(prints, file),
      );
      return same ? [[key, marks[key]] as const] : [];
    });
    const next: Marks = Object.fromEntries(kept);
    if (Object.keys(next).length !== Object.keys(marks).length)
      this.save(dir, next);
  }

  /** Removes every mark of the directory. */
  clear(dir: string): void {
    if (Object.keys(this.marks(dir)).length) this.save(dir, {});
  }

  private marks(dir: string): Marks {
    const all = this.stored();
    return Object.hasOwn(all, dir) ? all[dir] : {};
  }

  private save(dir: string, marks: Marks): void {
    const all = { ...this.stored(), [dir]: marks };
    if (!Object.keys(marks).length) delete all[dir];
    this.stored.set(all);
    try {
      this.storage?.setItem(GUIDE_VIEWED_KEY, JSON.stringify(all));
    } catch {
      // storage full or blocked: the marks just do not persist
    }
  }

  private read(): Stored {
    try {
      const parsed: unknown = JSON.parse(
        this.storage?.getItem(GUIDE_VIEWED_KEY) ?? "{}",
      );
      return isRecordOf(parsed, isMarks) ? parsed : {};
    } catch {
      return {};
    }
  }
}
