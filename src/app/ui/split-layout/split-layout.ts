import { NgTemplateOutlet } from "@angular/common";
import {
  AfterViewInit,
  ChangeDetectionStrategy,
  ChangeDetectorRef,
  Component,
  ContentChild,
  ElementRef,
  EventEmitter,
  Input,
  OnDestroy,
  Output,
  TemplateRef,
  inject,
  signal,
} from "@angular/core";
import { HxSplitter } from "@gravionlabs/helix-ui";
import { resizeSizes } from "../../core/editor-layout";

/** The smallest share of a pane, the share of an arrow key and that of Shift and an arrow key. */
const MIN = 0.1;
const STEP = 0.02;
const SHIFT_STEP = 0.1;

/** Fractions that fill the layout: `sizes` when they match `count`, else equal shares. */
export function paneSizes(sizes: readonly number[] | undefined, count: number): number[] {
  return sizes && sizes.length === count
    ? [...sizes]
    : Array.from({ length: count }, () => 1 / count);
}

/**
 * Panes side by side or stacked with an `hx-splitter` between each two. The `#pane` template
 * (`let-index`) renders each pane; sizes are fractions that sum to 1, while the splitter works in px
 * of the space the panes share. Decorator inputs: the specs run without the
 * Angular compiler transform.
 */
@Component({
  selector: "app-split-layout",
  imports: [HxSplitter, NgTemplateOutlet],
  templateUrl: "./split-layout.html",
  styleUrl: "./split-layout.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[class.column]": "direction === 'column'" },
})
export class SplitLayout implements AfterViewInit, OnDestroy {
  @Input() direction: "row" | "column" = "row";
  @Input({ required: true }) count = 0;
  @Input() sizes: readonly number[] | undefined;
  @Output() readonly sizesChange = new EventEmitter<number[]>();
  @ContentChild("pane") pane: TemplateRef<{ $implicit: number }> | null = null;

  protected readonly step = STEP;
  /** The px the panes share; the start value stands until the layout is measured. */
  protected readonly extent = signal(1000);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly changes = inject(ChangeDetectorRef);
  private observer: ResizeObserver | null = null;

  /**
   * A change of `direction` or `count` moves the extent without a resize of the host, so a drag
   * measures it again. The splitter reads its start size on this event: render before it does.
   */
  private readonly onPointerDown = (event: Event): void => {
    if (!this.gutters().includes(event.target as HTMLElement)) return;
    this.measure();
    this.changes.detectChanges();
  };

  /** `hx-splitter` takes four steps with Shift; this layout keeps its larger step. */
  private readonly onShiftKey = (event: KeyboardEvent): void => {
    const index = this.gutters().indexOf(event.target as HTMLElement);
    if (!event.shiftKey || index < 0) return;
    const column = this.direction === "column";
    const back = event.key === (column ? "ArrowUp" : "ArrowLeft");
    const forward = event.key === (column ? "ArrowDown" : "ArrowRight");
    if (!back && !forward) return;
    event.preventDefault();
    event.stopPropagation();
    this.resize(index, forward ? SHIFT_STEP : -SHIFT_STEP);
  };

  constructor() {
    // Capture phase: both have to run before the splitter's own handlers.
    this.host.addEventListener("keydown", this.onShiftKey, true);
    this.host.addEventListener("pointerdown", this.onPointerDown, true);
  }

  ngAfterViewInit(): void {
    if (typeof ResizeObserver === "undefined") return;
    this.observer = new ResizeObserver(() => this.measure());
    this.observer.observe(this.host);
  }

  ngOnDestroy(): void {
    this.observer?.disconnect();
    this.host.removeEventListener("keydown", this.onShiftKey, true);
    this.host.removeEventListener("pointerdown", this.onPointerDown, true);
  }

  protected indexes(): number[] {
    return Array.from({ length: this.count }, (_, i) => i);
  }

  protected shares(): number[] {
    return paneSizes(this.sizes, this.count);
  }

  /** The smallest share of the two panes beside splitter `index`. */
  protected floor(index: number): number {
    const shares = this.shares();
    return Math.min(MIN, (shares[index] + shares[index + 1]) / 2);
  }

  protected resize(index: number, delta: number): void {
    this.sizesChange.emit(resizeSizes(this.shares(), index, delta, MIN));
  }

  /** The splitters of this layout, not those of a nested one. */
  private gutters(): HTMLElement[] {
    return [...this.host.children].filter((c): c is HTMLElement => c.localName === "hx-splitter");
  }

  private measure(): void {
    const column = this.direction === "column";
    const size = (el: HTMLElement) => (column ? el.offsetHeight : el.offsetWidth);
    const free = this.gutters().reduce((rest, g) => rest - size(g), size(this.host));
    // A hidden layout measures 0: keep the last size.
    if (free > 0) this.extent.set(free);
  }
}
