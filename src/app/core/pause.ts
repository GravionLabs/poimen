// The pause mark of a terminal (ADR 0033, #1512): the pause hook holds its agent at a usage limit.

/** `Terminal.paused` of the snapshot. */
export interface PauseMark {
  /** `five_hour`, `seven_day`, `seven_day_opus` or `seven_day_sonnet`. */
  window: string;
  /** When the window resets (RFC 3339); absent when unknown. */
  resets_at?: string;
}

export interface Pausable {
  paused?: PauseMark;
}

const WINDOWS: Record<string, string> = {
  five_hour: "5h",
  seven_day: "7d",
  seven_day_opus: "7d Opus",
  seven_day_sonnet: "7d Sonnet",
  premium_monthly: "premium",
  budget_day: "day budget",
  budget_month: "month budget",
};

const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/** The short name of a limit window; an unknown one keeps its own. */
export function windowLabel(window: string): string {
  return WINDOWS[window] ?? window;
}

/** `HH:MM` of today, with the weekday for another day; `undefined` for no readable time. */
function clockTime(iso: string | undefined, now: number): string | undefined {
  const at = new Date(iso ?? "");
  if (Number.isNaN(at.getTime())) return undefined;
  const two = (n: number) => String(n).padStart(2, "0");
  const time = `${two(at.getHours())}:${two(at.getMinutes())}`;
  return at.toDateString() === new Date(now).toDateString() ? time : `${DAYS[at.getDay()]} ${time}`;
}

/** `paused until 09:50 (Claude 5h 92 %)`; `utilization` is the used share 0 to 1, when known. */
export function pauseText(mark: PauseMark, utilization: number | undefined, now: number): string {
  const time = clockTime(mark.resets_at, now);
  const used = utilization === undefined ? "" : ` ${Math.round(utilization * 100)} %`;
  return `paused${time ? ` until ${time}` : ""} (Claude ${windowLabel(mark.window)}${used})`;
}
