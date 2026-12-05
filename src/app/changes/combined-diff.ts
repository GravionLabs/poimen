import {
  AfterViewInit,
  ChangeDetectionStrategy,
  ChangeDetectorRef,
  Component,
  DestroyRef,
  ElementRef,
  EventEmitter,
  Input,
  Output,
  QueryList,
  ViewChildren,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxTooltip } from "@gravionlabs/helix-ui";
import {
  Changes,
  statusLetter,
  type ChangedFile,
  type DiffLayout,
  type FileContent,
} from "./changes";
import { joinPath } from "../core/external-editor";
import type { FindingMark } from "./comment-extension";
import { DiffEditor } from "./diff-editor";
import { ImageDiff } from "./image-diff";
import { LineComments } from "./line-comments";

/** px of one diff line and of a header, for the height of a section that is not mounted. */
const LINE_HEIGHT = 18;
const HEADER_HEIGHT = 32;
const MIN_ESTIMATE = 80;
const MAX_ESTIMATE = 2400;
/** Sections within this distance of the viewport are mounted. */
const NEAR = "800px 0px";

type Entry = { content: FileContent } | { error: string } | "loading";

/** The height a section takes before it is measured: from its changed lines. */
export function estimateHeight(file: ChangedFile): number {
  const lines = file.binary ? 2 : file.additions + file.deletions + 8;
  return HEADER_HEIGHT + Math.min(MAX_ESTIMATE, Math.max(MIN_ESTIMATE, lines * LINE_HEIGHT));
}

/**
 * Every changed file one below the other in one scroll (#1322). Only sections near the viewport
 * mount a diff (and read their file); the others keep a height estimate, or the height they had
 * when they were last mounted.
 */
@Component({
  selector: "app-combined-diff",
  imports: [DiffEditor, ImageDiff, HxButton, HxTooltip],
  templateUrl: "./combined-diff.html",
  styles: `
    :host {
      flex: 1;
      display: block;
      min-height: 0;
      min-width: 0;
    }
    .scroll {
      height: 100%;
      overflow: auto;
      position: relative;
    }
    .section {
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .head {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      height: 32px;
      box-sizing: border-box;
      padding: 0 var(--h-space-2);
      position: sticky;
      top: 0;
      z-index: 1;
      background: var(--h-content-background);
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .head.current {
      background: var(--h-content-hover-background);
    }
    .path {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      font-family: var(--font-mono);
    }
    .stat {
      font-family: var(--font-mono);
      color: var(--h-text-muted-color);
    }
    .add {
      color: var(--term-ansi-2);
    }
    .del {
      color: var(--term-ansi-1);
    }
    .note {
      margin: 0;
      padding: var(--h-space-3);
      color: var(--h-text-muted-color);
      display: flex;
      align-items: center;
      gap: var(--h-space-3);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class CombinedDiff implements AfterViewInit {
  protected readonly changes = inject(Changes);
  protected readonly lineComments = inject(LineComments);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly cdr = inject(ChangeDetectorRef);

  protected readonly files = signal<readonly ChangedFile[]>([]);
  protected readonly mode = signal<DiffLayout>("split");
  /** The files in the list: the sections, in the order of the list. */
  @Input({ required: true }) set list(value: readonly ChangedFile[]) {
    this.files.set(value);
  }
  @Input() set layout(value: DiffLayout) {
    this.mode.set(value);
  }
  /** The git directory the paths are relative to (the line menu, #1325). */
  @Input() repoDir: string | null = null;
  /** The file the list has selected; a change the view did not report itself scrolls to it. */
  @Input() set selected(path: string | null) {
    this.wanted.set(path);
  }
  /** The findings of a file as markers of its section. */
  @Input() marksFor: (path: string) => readonly FindingMark[] = () => [];
  @Input() onLineChosen: ((chosen: { path: string; line: number }) => void) | null = null;
  /** The file in view while scrolling. */
  @Output() readonly inView = new EventEmitter<string>();
  @Output() readonly findingSent = new EventEmitter<{ path: string; id: string; quote: string }>();

  private readonly wanted = signal<string | null>(null);
  /** Sections near the viewport. */
  protected readonly near = signal<ReadonlySet<string>>(new Set());
  protected readonly collapsed = signal<ReadonlySet<string>>(new Set());
  protected readonly entries = signal<ReadonlyMap<string, Entry>>(new Map());
  private readonly heights = new Map<string, number>();
  private reported: string | null = null;
  /** A file to scroll to whose section was not rendered yet (before `ngAfterViewInit`, a new list). */
  private pending: string | null = null;
  /** The next scroll event comes from `scrollTo`: the clicked file stays the one in view. */
  private programmatic = false;
  private observer: IntersectionObserver | null = null;
  private observed = new Map<string, Element>();
  private listRun: unknown = null;

  @ViewChildren("section") private sections!: QueryList<ElementRef<HTMLElement>>;

  protected readonly statusLetter = statusLetter;

  constructor() {
    // A new list (refresh, stage, a finished agent) drops what was read.
    effect(() => {
      const list = this.changes.list();
      if (list === this.listRun) return;
      this.listRun = list;
      untracked(() => this.entries.set(new Map()));
    });
    // A mounted section reads its file once.
    effect(() => {
      const near = this.near();
      const collapsed = this.collapsed();
      const entries = this.entries();
      const files = this.files();
      untracked(() => {
        for (const file of files) {
          if (near.has(file.path) && !collapsed.has(file.path) && !entries.has(file.path)) {
            void this.load(file.path, false);
          }
        }
      });
    });
    // A file chosen in the list scrolls to its section.
    effect(() => {
      const path = this.wanted();
      this.files();
      if (path && path !== this.reported) untracked(() => this.scrollTo(path));
      else this.pending = null;
    });
    inject(DestroyRef).onDestroy(() => this.observer?.disconnect());
  }

  ngAfterViewInit(): void {
    if (typeof IntersectionObserver !== "undefined") {
      this.observer = new IntersectionObserver(
        (entries) => {
          const next = new Set(this.near());
          for (const entry of entries) {
            const path = (entry.target as HTMLElement).dataset["path"];
            if (!path) continue;
            if (entry.isIntersecting) next.add(path);
            else {
              next.delete(path);
              this.remember(path, entry.target as HTMLElement);
            }
          }
          this.near.set(next);
          this.cdr.markForCheck();
        },
        { root: this.host.nativeElement.querySelector(".scroll"), rootMargin: NEAR },
      );
    }
    this.syncObserved();
    this.scrollToPending();
    this.sections.changes.subscribe(() => {
      this.syncObserved();
      this.scrollToPending();
    });
  }

  private scrollToPending(): void {
    if (this.pending !== null) this.scrollTo(this.pending);
  }

  private syncObserved(): void {
    const now = new Map<string, Element>();
    for (const ref of this.sections)
      now.set(ref.nativeElement.dataset["path"] ?? "", ref.nativeElement);
    for (const [path, el] of this.observed) {
      if (now.get(path) !== el) this.observer?.unobserve(el);
    }
    for (const [path, el] of now) {
      if (this.observed.get(path) !== el) this.observer?.observe(el);
    }
    this.observed = now;
  }

  private remember(path: string, el: HTMLElement): void {
    const height = el.offsetHeight;
    if (height > 0) this.heights.set(path, height);
  }

  /**
   * The estimate or remembered height holds the place of a section only until its diff is shown:
   * a mounted section with its content takes its real height, which `remember` then measures.
   */
  /** The new side of a file that is neither deleted, conflicted nor read with "Load diff" is editable (#1338). */
  protected editPathOf(file: ChangedFile): string | null {
    if (!this.repoDir || file.status === "deleted" || file.conflicted) return null;
    return this.changes.forced().has(file.path) ? null : joinPath(this.repoDir, file.path);
  }

  protected minHeight(file: ChangedFile): number | null {
    if (this.collapsed().has(file.path)) return null;
    const entry = this.entries().get(file.path);
    if (this.mounted(file.path) && entry !== undefined && entry !== "loading") return null;
    return this.heights.get(file.path) ?? estimateHeight(file);
  }

  protected mounted(path: string): boolean {
    return this.near().has(path) && !this.collapsed().has(path);
  }

  protected toggle(path: string): void {
    const next = new Set(this.collapsed());
    if (!next.delete(path)) next.add(path);
    this.collapsed.set(next);
  }

  protected entry(path: string): Entry | undefined {
    return this.entries().get(path);
  }

  protected contentOf(path: string): FileContent | null {
    const entry = this.entries().get(path);
    return entry && typeof entry === "object" && "content" in entry ? entry.content : null;
  }

  protected errorOf(path: string): string | null {
    const entry = this.entries().get(path);
    return entry && typeof entry === "object" && "error" in entry ? entry.error : null;
  }

  protected async load(path: string, full: boolean): Promise<void> {
    const run = this.listRun;
    this.entries.update((m) => new Map(m).set(path, "loading"));
    let entry: Entry;
    try {
      entry = { content: await this.changes.fetchFile(path, full) };
    } catch (error) {
      entry = { error: String(error) };
    }
    if (run !== this.listRun) return;
    this.entries.update((m) => new Map(m).set(path, entry));
    this.cdr.markForCheck();
  }

  private sectionOf(path: string): HTMLElement | undefined {
    return this.sections?.find((s) => s.nativeElement.dataset["path"] === path)?.nativeElement;
  }

  /**
   * Scrolls the section of a file to the top of the view: a file chosen in the list, also the one
   * already selected. Before the section is rendered the scroll waits for it.
   */
  scrollTo(path: string): void {
    const el = this.sectionOf(path);
    const scroller = this.host.nativeElement.querySelector<HTMLElement>(".scroll");
    if (!el || !scroller) {
      this.pending = path;
      return;
    }
    this.pending = null;
    this.reported = path;
    const before = scroller.scrollTop;
    scroller.scrollTop = el.offsetTop;
    // No scroll event fires when the view did not move (already there, or at the end of the
    // scroll); the next one is the user's.
    this.programmatic = scroller.scrollTop !== before;
  }

  /** The first section whose end is below the top of the view is the file in view. */
  protected onScroll(event: Event): void {
    if (this.programmatic) {
      this.programmatic = false;
      return;
    }
    const scroller = event.target as HTMLElement;
    const top = scroller.scrollTop;
    for (const file of this.files()) {
      const el = this.sectionOf(file.path);
      if (!el || el.offsetTop + el.offsetHeight <= top + 1) continue;
      if (file.path !== this.reported) {
        this.reported = file.path;
        this.inView.emit(file.path);
      }
      return;
    }
  }

  protected commentsOf(path: string) {
    return this.lineComments.forFile(path);
  }
}
