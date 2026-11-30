import { NgComponentOutlet } from "@angular/common";
import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { EDITOR_MIN_WIDTH, SPACE_PANEL_MIN_WIDTH } from "../core/space-panel-state";
import { SpacesStore } from "../core/spaces-store";
import { UiState } from "../core/ui-state";
import { Icon } from "../ui/icon/icon";
import { ActiveSpace } from "./active-space";
import { SPACE_PANEL_SECTIONS } from "./sections";

/** Keyboard step of the resize handle in px; Shift takes four, as the sidebar's. */
const STEP = 10;

/** The panel on the right of the editor area: collapsible sections of the active space. */
@Component({
  selector: "app-space-panel",
  imports: [HxButton, Icon, NgComponentOutlet],
  templateUrl: "./space-panel.html",
  styleUrl: "./space-panel.css",
  host: {
    role: "complementary",
    "aria-label": "Space panel",
    "[style.width.px]": "panel.width()",
  },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SpacePanel {
  protected readonly panel = inject(UiState).spacePanel;
  protected readonly space = inject(ActiveSpace).space;
  private readonly store = inject(SpacesStore);
  private readonly allSections = inject(SPACE_PANEL_SECTIONS);
  /** The sections that have something to show for the active space. */
  protected readonly sections = computed(() => {
    const space = this.space();
    if (!space) return [];
    const context = {
      node: this.store.spaces().find((n) => n.workspace.space_id === space.space_id),
      pull: space.cwd ? this.store.pulls().get(space.cwd) : undefined,
    };
    return this.allSections.filter((section) => section.visible?.(context) ?? true);
  });
  private readonly host: ElementRef<HTMLElement> = inject(ElementRef);
  protected readonly minWidth = SPACE_PANEL_MIN_WIDTH;
  /** The widest the window allowed at the last measure, for assistive technology. */
  protected readonly maxWidth = signal<number | null>(null);
  private drag: { x: number; width: number; max: number } | null = null;

  /**
   * The widest width that leaves the editor area, the panel's neighbor in the shell, its minimum,
   * and the width a resize starts from: the stored one, or that widest one when the shell shrank
   * the panel. The sum of the two rendered widths holds also before a new width is rendered.
   */
  protected measure(): { width: number; max: number } {
    const panel = this.host.nativeElement;
    const main = panel.parentElement?.querySelector(":scope > .hx-app-shell-main");
    const max = main
      ? panel.getBoundingClientRect().width + main.getBoundingClientRect().width - EDITOR_MIN_WIDTH
      : Number.POSITIVE_INFINITY;
    this.maxWidth.set(Number.isFinite(max) ? Math.max(this.minWidth, Math.round(max)) : null);
    return { width: Math.max(this.minWidth, Math.min(this.panel.width(), max)), max };
  }

  protected dragStart(event: PointerEvent): void {
    if (event.button > 0) return;
    this.drag = { x: event.clientX, ...this.measure() };
    (event.target as HTMLElement).setPointerCapture?.(event.pointerId);
    event.preventDefault();
  }

  protected dragMove(event: PointerEvent): void {
    if (!this.drag) return;
    // The handle is on the left edge: moving left widens.
    this.panel.setWidth(this.drag.width + this.drag.x - event.clientX, this.drag.max);
  }

  protected dragEnd(event: PointerEvent): void {
    if (!this.drag) return;
    this.drag = null;
    (event.target as HTMLElement).releasePointerCapture?.(event.pointerId);
  }

  protected resizeKey(event: KeyboardEvent): void {
    const { width, max } = this.measure();
    const step = STEP * (event.shiftKey ? 4 : 1);
    const targets: Record<string, number> = {
      ArrowLeft: width + step,
      ArrowRight: width - step,
      Home: this.minWidth,
      End: max,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    // Without a neighbor to measure, End has no target.
    if (Number.isFinite(target)) this.panel.setWidth(target, max);
  }
}
