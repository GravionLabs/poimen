// The widths of the Events tab columns, stored with the UI state.

/** Columns of the Events tab whose width the user can change, in px. */
export type EventColumn = "time" | "task" | "result";
export const EVENT_COLUMN_MIN = 40;
export const EVENT_COLUMN_MAX = 600;
export const EVENT_COLUMN_DEFAULTS: Readonly<Record<EventColumn, number>> = {
  time: 66,
  task: 140,
  result: 90,
};

export function clampEventColumn(width: number, fallback: number): number {
  if (!Number.isFinite(width)) return fallback;
  return Math.min(EVENT_COLUMN_MAX, Math.max(EVENT_COLUMN_MIN, Math.round(width)));
}

export function parseEventColumns(
  value: unknown,
): Partial<Record<EventColumn, number>> | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const out: Partial<Record<EventColumn, number>> = {};
  for (const key of Object.keys(EVENT_COLUMN_DEFAULTS) as EventColumn[]) {
    const width = (value as Record<string, unknown>)[key];
    if (typeof width === "number" && Number.isFinite(width)) {
      out[key] = clampEventColumn(width, EVENT_COLUMN_DEFAULTS[key]);
    }
  }
  return Object.keys(out).length ? out : undefined;
}
