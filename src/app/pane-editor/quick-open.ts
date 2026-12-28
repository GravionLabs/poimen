import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  EventEmitter,
  Input,
  Output,
  afterNextRender,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxField, HxInput, HxList, HxListRow, HxMessage } from "@gravionlabs/helix-ui";
import { titleParts } from "../command-palette/title-parts";
import { fuzzyPositions } from "../core/fuzzy-positions";
import { joinPath } from "../core/path";
import { TauriBridge } from "../core/tauri";

/** The rows asked of `fs_search`. */
export const QUICK_OPEN_LIMIT = 50;

/**
 * The characters of the relative path `path` that match `query`: within the file name when it
 * matches there, as `fs_search` ranks, else across the whole path.
 */
export function pathPositions(query: string, path: string): number[] {
  const wanted = query.replace(/\\/g, "/");
  const start = path.lastIndexOf("/") + 1;
  const name = fuzzyPositions(wanted, path.slice(start));
  if (name) return name.map((p) => p + start);
  return fuzzyPositions(wanted, path) ?? [];
}

interface Found {
  query: string;
  paths: readonly string[];
}

/**
 * Quick open of a pane editor (#1403): type to search the files below `root`, arrows to move,
 * Enter to pick, Escape to close. The backend searches and ranks; ignored files are not in it.
 */
@Component({
  selector: "app-quick-open",
  imports: [HxField, HxInput, HxList, HxListRow, HxMessage],
  templateUrl: "./quick-open.html",
  styleUrl: "./quick-open.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class QuickOpen {
  private readonly bridge = inject(TauriBridge);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  // Decorator inputs: the specs run without Angular's compiler transform.
  private rootDir = "";
  @Input({ required: true }) set root(value: string) {
    if (value === this.rootDir) return;
    this.rootDir = value;
    this.found.set(null);
    void this.search();
  }
  /** The absolute path of the picked file. */
  @Output() readonly picked = new EventEmitter<string>();
  @Output() readonly closed = new EventEmitter<void>();

  protected readonly query = signal("");
  /** The last answer and the query it belongs to; `null` before the first one. */
  protected readonly found = signal<Found | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly selected = signal(0);
  protected readonly rows = computed(() => {
    const found = this.found();
    if (!found) return [];
    return found.paths.map((path) => ({
      path,
      parts: titleParts(path, pathPositions(found.query, path)),
    }));
  });
  private searching = false;

  constructor() {
    afterNextRender(() => this.host.nativeElement.querySelector("input")?.focus());
  }

  /** One search at a time; when the query moved on meanwhile, the latest one follows. */
  private async search(): Promise<void> {
    if (this.searching) return;
    this.searching = true;
    const root = this.rootDir;
    const query = this.query();
    try {
      const paths = await this.bridge.invoke<string[]>("fs_search", {
        root,
        query,
        limit: QUICK_OPEN_LIMIT,
      });
      if (root === this.rootDir) {
        this.found.set({ query, paths });
        this.selected.set(0);
        this.error.set(null);
      }
    } catch (e) {
      if (root === this.rootDir) {
        this.found.set({ query, paths: [] });
        this.error.set(e instanceof Error ? e.message : String(e));
      }
    } finally {
      this.searching = false;
    }
    if (root !== this.rootDir || query !== this.query()) await this.search();
  }

  protected type(event: Event): void {
    this.query.set((event.target as HTMLInputElement).value);
    void this.search();
  }

  protected key(event: KeyboardEvent): void {
    if (event.key === "ArrowDown") this.move(1);
    else if (event.key === "ArrowUp") this.move(-1);
    else if (event.key === "Enter") {
      // Rows of an earlier query are not what the typed one asks for.
      if (this.found()?.query === this.query()) this.pick(this.selected());
    } else if (event.key === "Escape") this.closed.emit();
    // The list has a tab stop of its own; quick open is driven from the field.
    else if (event.key !== "Tab") return;
    event.preventDefault();
    event.stopPropagation();
  }

  private move(step: number): void {
    const count = this.rows().length;
    if (!count) return;
    this.selected.set((this.selected() + step + count) % count);
    queueMicrotask(() =>
      this.host.nativeElement
        .querySelector(".hx-list-row-selected")
        ?.scrollIntoView({ block: "nearest" }),
    );
  }

  protected pick(index: number): void {
    const row = this.rows()[index];
    if (row) this.picked.emit(row.path.split("/").reduce(joinPath, this.rootDir));
  }
}
