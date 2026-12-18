/** `schedule.list` of poimen-server (#1000, `docs/protocol.md` "Schedules"), as the app shows it. */
export type ScheduleOutcome = "running" | "ok" | "failed" | "skipped";

export interface ScheduleResult {
  outcome: ScheduleOutcome;
  at_ms: number;
  reason?: string;
}

export interface ScheduleRun {
  terminal_id: string;
  due_ms: number;
  started_ms: number;
  ended_ms?: number;
  exit_code?: number;
  outcome: ScheduleOutcome;
}

/** `command`: an entry of `schedules[]`; `script`: a registered agent script (#1096, protocol 14). */
export type ScheduleKind = "command" | "script";

export interface Schedule {
  key: string;
  /** Absent from a server before protocol 14: `command`. */
  kind?: ScheduleKind;
  cron: string;
  timezone: string;
  /** A GitHub trigger of a script in words (#1842); `cron` is then empty. */
  github?: string;
  /** The directory of the run; the repository root of a script. */
  dir: string;
  /** The task mode; the script path relative to the root for a script. */
  mode: string;
  /** A script: its repository root and its path relative to it. */
  root?: string;
  path?: string;
  /** The machine of a remote script (#1599): the app starts its runs there. */
  machine?: string;
  enabled: boolean;
  /** Why the schedule cannot run (a script); it then has no `next_ms`. */
  reason?: string;
  next_ms?: number;
  last?: ScheduleResult;
  /** A gh-aw workflow with event triggers (#2193): the last event that fired one, in words. */
  triggered_by?: string;
  runs?: ScheduleRun[];
}

export interface ScheduleList {
  paused: boolean;
  schedules: Schedule[];
}

/** A failed run, or the collapsed skips of one reason, of `schedule.alerts` (#1308). */
export interface ScheduleAlert {
  /** Stays the same while skips are added to the alert. */
  id: number;
  /** Grows with every change; the acknowledgement removes up to one. */
  seq: number;
  key: string;
  dir: string;
  mode: string;
  outcome: ScheduleOutcome;
  reason?: string;
  /** The last time. */
  at_ms: number;
  count: number;
}

/** What a notification says about an alert; `count` is how often the skip happened. */
export function alertMessage(alert: ScheduleAlert, count: number): string {
  const what = alert.outcome === "failed" ? "failed" : "skipped";
  const times = count > 1 ? ` ${count} times` : "";
  const reason = alert.reason ? `: ${alert.reason}` : "";
  return `Scheduled run ${alert.mode} in ${alert.dir} ${what}${times}${reason}`;
}

/** A run with the schedule it belongs to. */
export interface ScheduledRun extends ScheduleRun {
  key: string;
  mode: string;
  dir: string;
  /** The machine of the run's terminal (#1599); `terminal_id` is its id there. */
  machine?: string;
}

/** The schedules that run next: enabled with a next run, none while all are paused. */
export function activeSchedules(list: ScheduleList): (Schedule & { next_ms: number })[] {
  if (list.paused) return [];
  return list.schedules.filter(
    (s): s is Schedule & { next_ms: number } => s.enabled && s.next_ms !== undefined,
  );
}

/** What the status bar says about the schedules. */
export interface ScheduleHint {
  text: string;
  tooltip: string;
}

/**
 * The status bar hint (#1309): the next run of the active schedules, or that they are paused;
 * `null` without a schedule that would run.
 */
export function scheduleHint(list: ScheduleList, now: number): ScheduleHint | null {
  // While paused the server sends no `next_ms`, so any enabled schedule that could run counts.
  if (list.paused && list.schedules.some((s) => s.enabled && !s.reason)) {
    return { text: "Schedules paused", tooltip: "No schedule runs while they are paused" };
  }
  const [next] = activeSchedules(list).sort((a, b) => a.next_ms - b.next_ms);
  if (!next) return null;
  return {
    text: `Schedules · next ${shortTime(next.next_ms, now)}`,
    tooltip: `Next: ${next.mode} in ${next.dir}`,
  };
}

/** The schedules of `schedules[]` in the user config: a script schedule is switched elsewhere. */
export function commandSchedules(list: ScheduleList): Schedule[] {
  return list.schedules.filter((s) => (s.kind ?? "command") === "command");
}

/** The schedules of agent scripts (#1096): one per trigger of a registered script. */
export function scriptSchedules(list: ScheduleList): Schedule[] {
  return list.schedules.filter((s) => s.kind === "script");
}

/** The schedule of one script as the Scripts tab and the settings show it (#1358). */
export interface ScriptScheduleState {
  root: string;
  path: string;
  /** The machine of a remote script (#1599). */
  machine?: string;
  /** The switch: `triggers.disabledScripts` does not list the script. */
  enabled: boolean;
  /** Why it cannot run; the first reason of its triggers. */
  reason?: string;
  /** The soonest next run of its triggers. */
  next_ms?: number;
  /** The newest last result of its triggers. */
  last?: ScheduleResult;
  cron: string[];
  /** Its GitHub triggers in words, each with why it does not run unless `reason` says it. */
  github: string[];
  /** The last event that fired a trigger of a gh-aw workflow (#2193). */
  triggeredBy?: string;
}

/** The GitHub triggers of `rows` in words (#1842), with the reasons other than `said`. */
function githubTexts(rows: readonly Schedule[], said: string | undefined): string[] {
  return rows.map((s) => (s.reason && s.reason !== said ? `${s.github}: ${s.reason}` : s.github!));
}

/** The script schedules grouped by script (root and path); a script with two triggers is one. */
export function scriptScheduleStates(list: ScheduleList): ScriptScheduleState[] {
  const states = new Map<string, ScriptScheduleState>();
  const github = new Map<string, Schedule[]>();
  for (const s of scriptSchedules(list)) {
    if (s.root === undefined || s.path === undefined) continue;
    const key = scriptScheduleKey(s.machine, s.root, s.path);
    const state: ScriptScheduleState = states.get(key) ?? {
      root: s.root,
      path: s.path,
      ...(s.machine === undefined ? {} : { machine: s.machine }),
      enabled: s.enabled,
      cron: [],
      github: [],
    };
    if (s.cron) state.cron.push(`${s.cron} ${s.timezone}`);
    if (s.triggered_by) state.triggeredBy = s.triggered_by;
    // A GitHub trigger that does not run leaves the script's schedule alone.
    if (s.github) github.set(key, [...(github.get(key) ?? []), s]);
    else state.reason ??= s.reason;
    if (s.next_ms !== undefined && (state.next_ms === undefined || s.next_ms < state.next_ms)) {
      state.next_ms = s.next_ms;
    }
    if (s.last && (!state.last || s.last.at_ms > state.last.at_ms)) state.last = s.last;
    states.set(key, state);
  }
  for (const [key, rows] of github) {
    const state = states.get(key)!;
    if (state.cron.length === 0) state.reason ??= rows[0].reason;
    state.github = githubTexts(rows, state.reason);
  }
  return [...states.values()];
}

/** The key of a script's schedule: its machine (none on this one), root and path. */
export function scriptScheduleKey(machine: string | undefined | null, root: string, path: string) {
  return `${machine ?? ""}\u0000${root}\u0000${path}`;
}

/**
 * The root of a script schedule as `triggers.disabledScripts` and `trustedScripts` know it:
 * `<machine>::<root>` for a machine's script (#1599).
 */
export function scheduleRootKey(s: { root: string; machine?: string | undefined }): string {
  return s.machine === undefined ? s.root : `${s.machine}::${s.root}`;
}

/** The text of the next run of a script schedule. */
export function scriptNextText(s: ScriptScheduleState, paused: boolean): string {
  if (!s.enabled) return "Off";
  if (s.reason) return "Not scheduled";
  if (paused) return "Paused";
  if (s.next_ms !== undefined) return scheduleTime(s.next_ms);
  return s.github.length > 0 && s.cron.length === 0 ? "On GitHub events" : "Never";
}

/** A local time as `09:00`, with the day (`Jan 10 09:00`) when it is not the day of `now`. */
export function shortTime(ms: number, now: number): string {
  const d = new Date(ms);
  const time = scheduleTime(ms).slice(-5);
  if (d.toDateString() === new Date(now).toDateString()) return time;
  return `${d.toLocaleDateString("en-US", { month: "short", day: "numeric" })} ${time}`;
}

/** The runs of all schedules, newest first. */
export function scheduledRuns(list: ScheduleList): ScheduledRun[] {
  return list.schedules
    .flatMap((s) =>
      (s.runs ?? []).map((r) => ({
        ...r,
        key: s.key,
        mode: s.mode,
        dir: s.dir,
        ...(s.machine === undefined ? {} : { machine: s.machine }),
      })),
    )
    .sort((a, b) => b.started_ms - a.started_ms);
}

/** A time as `2026-01-10 09:00` in the local time zone. */
export function scheduleTime(ms: number): string {
  const d = new Date(ms);
  const two = (n: number) => String(n).padStart(2, "0");
  const day = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
  return `${day} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

export function nextRunText(s: Schedule, paused: boolean): string {
  if (!s.enabled) return "Off";
  if (paused) return "Paused";
  return s.next_ms === undefined ? "Never" : scheduleTime(s.next_ms);
}

export function lastResultText(last: ScheduleResult | undefined): string {
  if (!last) return "No run yet";
  const reason = last.reason ? `: ${last.reason}` : "";
  return `${last.outcome}${reason} (${scheduleTime(last.at_ms)})`;
}

export function outcomeSeverity(outcome: ScheduleOutcome): "info" | "success" | "danger" | "warn" {
  if (outcome === "running") return "info";
  if (outcome === "ok") return "success";
  return outcome === "failed" ? "danger" : "warn";
}
