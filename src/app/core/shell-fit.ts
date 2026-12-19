import { DestroyRef, Injectable, computed, inject, signal } from "@angular/core";
import { EDITOR_MIN_WIDTH, SPACE_PANEL_MIN_WIDTH } from "./space-panel-state";
import { SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, UiState } from "./ui-state";

/** The shell beside the sidebar, the editor area and the panel: padding, the two bars and their gaps. */
const CHROME_WIDTH = 100;
/** The gap between the sidebar or the panel and the editor area. */
const GAP = 4;

export interface ShellFit {
  /** Whether the project panel fits beside the sidebar at its saved width and the editor area. */
  panelFits: boolean;
  /** The widest the sidebar may be now. */
  sidebarMax: number;
}

/**
 * How the shell gives way in a narrow window (#2309): first the project panel collapses to its
 * rail, then the sidebar shrinks toward its minimum so the editor area keeps its own. It only
 * gives way for a panel that is open; nothing of this is saved.
 */
export function shellFit(
  windowWidth: number,
  sidebar: { width: number; collapsed: boolean },
  panelOpen: boolean,
): ShellFit {
  const sidebarSpace = sidebar.collapsed ? 0 : sidebar.width + GAP;
  const panelFits =
    windowWidth >= CHROME_WIDTH + sidebarSpace + EDITOR_MIN_WIDTH + GAP + SPACE_PANEL_MIN_WIDTH;
  const room = windowWidth - CHROME_WIDTH - GAP - EDITOR_MIN_WIDTH;
  const sidebarMax =
    panelOpen && !panelFits
      ? Math.max(SIDEBAR_MIN_WIDTH, Math.min(SIDEBAR_MAX_WIDTH, room))
      : SIDEBAR_MAX_WIDTH;
  return { panelFits, sidebarMax };
}

/** The shell's fit for the current window width. */
@Injectable({ providedIn: "root" })
export class ShellWidth {
  private readonly ui = inject(UiState);
  private readonly windowWidth = signal(window.innerWidth);
  private readonly fit = computed(() =>
    shellFit(
      this.windowWidth(),
      { width: this.ui.sidebarWidth(), collapsed: this.ui.sidebarCollapsed() },
      this.ui.spacePanel.open(),
    ),
  );

  /** Whether there is room for the project panel. */
  readonly panelFits = computed(() => this.fit().panelFits);
  /** Whether the project panel is on screen: open in the saved state and there is room. */
  readonly panelShown = computed(() => this.ui.spacePanel.open() && this.panelFits());
  readonly sidebarMax = computed(() => this.fit().sidebarMax);
  readonly sidebarMin = SIDEBAR_MIN_WIDTH;
  /** The sidebar width to show; the saved one stays in `UiState`. */
  readonly sidebarWidth = computed(() => Math.min(this.ui.sidebarWidth(), this.sidebarMax()));

  /** A width the user gave the sidebar. Pushing against the limit of a narrow window keeps the wider saved one. */
  resizeSidebar(width: number): void {
    const saved = this.ui.sidebarWidth();
    const atLimit = width >= this.sidebarMax() && saved > width;
    if (width !== saved && !atLimit) this.ui.setSidebarWidth(width);
  }

  constructor() {
    const resize = () => this.windowWidth.set(window.innerWidth);
    window.addEventListener("resize", resize);
    inject(DestroyRef).onDestroy(() => window.removeEventListener("resize", resize));
  }
}
