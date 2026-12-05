import {
  DestroyRef,
  effect,
  Injectable,
  computed,
  inject,
  signal,
  type Signal,
  type TemplateRef,
} from "@angular/core";
import { SpacesStore } from "../core/spaces-store";
import { DEFAULT_SPACE_PANEL_VIEW } from "../core/space-panel-state";
import { UiState } from "../core/ui-state";
import { Keymap } from "../core/keymap";
import { ActiveSpace } from "./active-space";
import { projectRail } from "./project-rail";
import { SPACE_PANEL_SECTIONS, type SpacePanelSection } from "./sections";

/** The views of the right panel (#1632): which ones the active space has, which one shows. */
@Injectable({ providedIn: "root" })
export class PanelViews {
  private readonly panel = inject(UiState).spacePanel;
  private readonly space = inject(ActiveSpace).space;
  private readonly store = inject(SpacesStore);
  private readonly all = inject(SPACE_PANEL_SECTIONS);

  private readonly rail = projectRail(inject(Keymap));
  private readonly icons = signal<ReadonlyMap<string, TemplateRef<unknown>>>(new Map());

  /** A rail icon template for the view `id` (a signal: the input is set after construction). */
  registerIcon(id: Signal<string>, template: TemplateRef<unknown>): void {
    const destroyRef = inject(DestroyRef);
    effect(() => {
      this.icons.update((m) => new Map(m).set(id(), template));
    });
    destroyRef.onDestroy(() =>
      this.icons.update((m) => new Map([...m].filter(([, t]) => t !== template))),
    );
  }

  /** One rail item per visible view. */
  railItems() {
    return this.rail.items(this.views(), this.icons());
  }

  /** Every registered view, visible or not. */
  readonly registered: readonly SpacePanelSection[] = this.all;

  /** The views that have something to show; without an active space only the unconditional ones. */
  readonly views = computed(() => {
    const space = this.space();
    const context = {
      node: space && this.store.spaces().find((n) => n.workspace.space_id === space.space_id),
      pull: space?.cwd ? this.store.pulls().get(space.cwd) : undefined,
    };
    return this.all.filter((view) => view.visible?.(context) ?? true);
  });

  /** The chosen view, or Files (the first one) when it is hidden now. */
  readonly shown = computed((): SpacePanelSection | undefined => {
    const views = this.views();
    return (
      views.find((v) => v.id === this.panel.view()) ??
      views.find((v) => v.id === DEFAULT_SPACE_PANEL_VIEW) ??
      views[0]
    );
  });

  /** The id of the view the rail marks: the shown one while the panel is open. */
  readonly marked = computed(() => (this.panel.open() ? (this.shown()?.id ?? null) : null));

  /** Whether `id` is a view the active space has. */
  has(id: string): boolean {
    return this.views().some((v) => v.id === id);
  }

  /** A rail item or command: opens the panel with `id`, or collapses it when `id` is shown. */
  toggle(id: string): void {
    if (!this.has(id)) return;
    if (this.panel.open() && this.shown()?.id === id) this.panel.close();
    else this.panel.show(id);
  }
}
