import { signal } from "@angular/core";

export const SPACE_PANEL_MIN_WIDTH = 220;
export const SPACE_PANEL_DEFAULT_WIDTH = 280;
/** What a resize of the space panel leaves for the editor area (also in `src/styles.css`). */
export const EDITOR_MIN_WIDTH = 320;

/** The part of the UI state the space panel persists. */
export interface StoredSpacePanel {
  open: boolean;
  width: number;
}

/** A width between the minimum and `max`; the minimum wins when `max` is below it. */
export function clampSpacePanelWidth(width: number, max = Number.POSITIVE_INFINITY): number {
  if (!Number.isFinite(width)) return SPACE_PANEL_DEFAULT_WIDTH;
  return Math.max(SPACE_PANEL_MIN_WIDTH, Math.round(Math.min(width, max)));
}

/** Reads the stored value; `undefined` when absent or malformed. */
export function parseSpacePanel(value: unknown): StoredSpacePanel | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const { open, width } = value as Record<string, unknown>;
  return {
    open: open === true,
    width: typeof width === "number" ? clampSpacePanelWidth(width) : SPACE_PANEL_DEFAULT_WIDTH,
  };
}

/** The space panel on the right (ADR 0023): shown, its width and its collapsed sections. */
export class SpacePanelState {
  readonly open;
  readonly width;
  /** Ids of the collapsed sections; kept while the app runs. */
  readonly collapsed = signal<ReadonlySet<string>>(new Set());
  private readonly save: () => void;

  constructor(stored: StoredSpacePanel | undefined, save: () => void) {
    this.open = signal(stored?.open ?? false);
    this.width = signal(stored?.width ?? SPACE_PANEL_DEFAULT_WIDTH);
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

  toggleSection(id: string): void {
    const next = new Set(this.collapsed());
    if (!next.delete(id)) next.add(id);
    this.collapsed.set(next);
  }

  /** `undefined` while nothing differs from the defaults. */
  stored(): StoredSpacePanel | undefined {
    const [open, width] = [this.open(), this.width()];
    return open || width !== SPACE_PANEL_DEFAULT_WIDTH ? { open, width } : undefined;
  }
}
