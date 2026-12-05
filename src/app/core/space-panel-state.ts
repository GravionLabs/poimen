import { signal } from "@angular/core";

export const SPACE_PANEL_MIN_WIDTH = 220;
export const SPACE_PANEL_DEFAULT_WIDTH = 280;
/** What a resize of the space panel leaves for the editor area (also in `src/styles.css`). */
export const EDITOR_MIN_WIDTH = 320;

/** The part of the UI state the space panel persists. */
export interface StoredSpacePanel {
  open: boolean;
  width: number;
  /** The id of the shown view; absent in state saved before #1632 (Files). */
  view?: string;
}

/** The view shown when none is stored, and the one the panel falls back to. */
export const DEFAULT_SPACE_PANEL_VIEW = "files";

/** A width between the minimum and `max`; the minimum wins when `max` is below it. */
export function clampSpacePanelWidth(width: number, max = Number.POSITIVE_INFINITY): number {
  if (!Number.isFinite(width)) return SPACE_PANEL_DEFAULT_WIDTH;
  return Math.max(SPACE_PANEL_MIN_WIDTH, Math.round(Math.min(width, max)));
}

/** Reads the stored value; `undefined` when absent or malformed. */
export function parseSpacePanel(value: unknown): StoredSpacePanel | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const { open, width, view } = value as Record<string, unknown>;
  return {
    open: open === true,
    width: typeof width === "number" ? clampSpacePanelWidth(width) : SPACE_PANEL_DEFAULT_WIDTH,
    ...(typeof view === "string" && view ? { view } : {}),
  };
}

/** The space panel on the right (ADR 0023): shown, its width and the view it shows. */
export class SpacePanelState {
  readonly open;
  readonly width;
  /** The id of the last chosen view; the panel shows Files instead while that one is hidden. */
  readonly view;
  private readonly save: () => void;

  constructor(stored: StoredSpacePanel | undefined, save: () => void) {
    this.open = signal(stored?.open ?? false);
    this.width = signal(stored?.width ?? SPACE_PANEL_DEFAULT_WIDTH);
    this.view = signal(stored?.view ?? DEFAULT_SPACE_PANEL_VIEW);
    this.save = save;
  }

  toggle(): void {
    this.open.update((open) => !open);
    this.save();
  }

  /** `max` is the widest the window allows now. */
  setWidth(width: number, max?: number): void {
    this.width.set(clampSpacePanelWidth(width, max));
    this.save();
  }

  /** Opens the panel with the view `id`. */
  show(id: string): void {
    this.view.set(id);
    this.open.set(true);
    this.save();
  }

  /** Collapses the panel. */
  close(): void {
    this.open.set(false);
    this.save();
  }

  /** `undefined` while nothing differs from the defaults. */
  stored(): StoredSpacePanel | undefined {
    const [open, width, view] = [this.open(), this.width(), this.view()];
    if (!open && width === SPACE_PANEL_DEFAULT_WIDTH && view === DEFAULT_SPACE_PANEL_VIEW) {
      return undefined;
    }
    return view === DEFAULT_SPACE_PANEL_VIEW ? { open, width } : { open, width, view };
  }
}
