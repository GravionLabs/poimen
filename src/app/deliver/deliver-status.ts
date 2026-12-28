/**
 * The live state of agent runs, read from the agent-events core (GravionLabs/agent-events,
 * `SPEC.md`): the backend folds the run files of the event directories (`agent_events.rs`, run
 * state of `run-state.schema.json` plus `tone`, `host`, `agent` and `events`). Displays are core
 * readers: nothing here reads a profile, and a run shows from the core alone. Runs of a remote
 * machine (#692) come the same way, folded by the app from the events its `poimen-server`
 * forwards, with the machine name on each card.
 * Everything here is pure; the Tauri side is `deliver.ts`.
 */

import { qualifyId } from "../core/snapshot";
import { eventRows, withLeftOpen, type RunEventRow } from "./run-wire";
import { parseAccepts, parseCommands, type CommandOutcome } from "./command-outcomes";

export type { RunEventRow };

/** The version of the events this build reads (`v`, as `SUPPORTED_V` of the backend). */
export const SUPPORTED_EVENTS = 1;

/** A run that is `running` and not updated for this long is stale. */
export const STALE_MS = 60 * 60 * 1000;

/** How the writer rated an event or a run; the displays map it to their palette, never the text. */
export type Tone = "neutral" | "info" | "success" | "warning" | "danger";
const TONES: readonly Tone[] = ["neutral", "info", "success", "warning", "danger"];

export type RunStatus = "running" | "finished" | "abandoned";
const STATUSES: readonly RunStatus[] = ["running", "finished", "abandoned"];

export type Outcome = "succeeded" | "failed" | "cancelled" | "skipped";
const OUTCOMES: readonly Outcome[] = ["succeeded", "failed", "cancelled", "skipped"];

export interface Link {
  rel: string;
  url: string;
  title: string | null;
}

/** What is worked on: `kind` is free text (`github.issue`, `github.milestone`, ...). */
export interface Subject {
  kind: string;
  id: string;
  title: string;
  url: string | null;
}

export interface Step {
  name: string;
  n: number | null;
  total: number | null;
  text: string | null;
}

export interface Progress {
  done: number;
  total: number;
  label: string | null;
}

/** A task that was started and not finished. */
export interface OpenTask {
  task: string;
  parent: string | null;
  subject: Subject;
  step: Step | null;
  progress: Progress | null;
  links: Link[];
}

export interface FinishedTask {
  task: string;
  outcome: Outcome;
  subject: Subject;
  reason: string | null;
  /** The human sentence of the outcome (#622); `reason` is the machine-readable code. */
  text: string | null;
  links: Link[];
}

export interface Attention {
  id: string;
  task: string | null;
  reason: string;
  /** The human sentence (#622), shown instead of `reason` when present. */
  text: string | null;
  /** The tone of the attention when the run state carries it; see {@link attentionTone}. */
  tone: Tone | null;
  needsYou: boolean;
  links: Link[];
  /** The answers the writer offers, when it lists any (#747). */
  choices?: string[];
}

/** A run as the panel shows it: the core run state plus tone and host. */
export interface DeliverStatus {
  run: string;
  status: RunStatus;
  /** `succeeded`, `failed` or `cancelled` once the run finished. */
  outcome: string | null;
  reason: string | null;
  /** The human sentence of the outcome (#622), shown instead of `reason` when present. */
  text: string | null;
  /** What the run as a whole works on (a milestone, a release). */
  subject: Subject | null;
  progress: Progress | null;
  tasks: OpenTask[];
  finished: FinishedTask[];
  attentions: Attention[];
  needsYou: boolean;
  links: Link[];
  tone: Tone;
  /** `host` of `run.started`: namespaced keys (`poimen.terminal`, `herdr.pane`). */
  host: Record<string, string>;
  harness: string | null;
  model: string | null;
  events: RunEventRow[];
  /** `accepts` of `run.started`: the command types the writer handles (#747). */
  accepts?: string[];
  /** The outcome of each command sent to the run, from its events. */
  commands?: CommandOutcome[];
  updated: string;
}

/** What the `deliver` event carries for one repository (`Read` of `deliver.rs`). */
export type DeliverRead =
  | { kind: "missing" }
  | { kind: "events"; runs: unknown[]; unknownVersion?: number | null };

/** The state of one card. */
export type CardState =
  | { kind: "ok"; status: DeliverStatus }
  | { kind: "events-version"; version: string }
  | { kind: "invalid"; error: string };

/** One card of the panel: a run of a repository (`run` is empty for a hint or an error). */
export interface DeliverCard {
  root: string;
  run: string;
  state: CardState;
  /** The machine the repository is on (#692); absent on this Mac. `root` is a path there. */
  machine?: string;
  /** The machine is not connected: the card shows the last known state. */
  offline?: boolean;
}

const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);
const isString = (v: unknown): v is string => typeof v === "string";
const isCount = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;
const str = (v: unknown): string | null => (isString(v) && v !== "" ? v : null);
const isTone = (v: unknown): v is Tone => TONES.includes(v as Tone);

function link(v: unknown): Link | null {
  if (!isObject(v)) return null;
  const rel = str(v["rel"]);
  const url = str(v["url"]);
  return rel && url ? { rel, url, title: str(v["title"]) } : null;
}

const links = (v: unknown): Link[] => (Array.isArray(v) ? v.flatMap((l) => link(l) ?? []) : []);

function subject(v: unknown): Subject | null {
  if (!isObject(v)) return null;
  const id = str(v["id"]) ?? "";
  const title = str(v["title"]) ?? id;
  if (!title) return null;
  return { kind: str(v["kind"]) ?? "", id, title, url: str(v["url"]) };
}

function step(v: unknown): Step | null {
  if (!isObject(v)) return null;
  const name = str(v["name"]);
  if (!name) return null;
  return {
    name,
    n: isCount(v["n"]) ? v["n"] : null,
    total: isCount(v["total"]) ? v["total"] : null,
    text: str(v["text"]),
  };
}

function progress(v: unknown): Progress | null {
  if (!isObject(v) || !isCount(v["done"]) || !isCount(v["total"])) return null;
  return { done: v["done"], total: v["total"], label: str(v["label"]) };
}

/** Tolerant: a malformed entry is dropped, the rest of the run still shows. */
function tasks(v: unknown): OpenTask[] {
  if (!Array.isArray(v)) return [];
  return v.flatMap((t) => {
    if (!isObject(t)) return [];
    const id = str(t["task"]);
    const sub = subject(t["subject"]);
    if (!id || !sub) return [];
    return [
      {
        task: id,
        parent: str(t["parent"]),
        subject: sub,
        step: step(t["step"]),
        progress: progress(t["progress"]),
        links: links(t["links"]),
      },
    ];
  });
}

function finishedTasks(v: unknown): FinishedTask[] {
  if (!isObject(v)) return [];
  return OUTCOMES.flatMap((outcome) => {
    const list = v[outcome];
    if (!Array.isArray(list)) return [];
    return list.flatMap((t) => {
      if (!isObject(t)) return [];
      const id = str(t["task"]);
      const sub = subject(t["subject"]);
      return id && sub
        ? [
            {
              task: id,
              outcome,
              subject: sub,
              reason: str(t["reason"]),
              text: str(t["text"]),
              links: links(t["links"]),
            },
          ]
        : [];
    });
  });
}

function attentions(v: unknown): Attention[] {
  if (!Array.isArray(v)) return [];
  return v.flatMap((a) => {
    if (!isObject(a)) return [];
    const id = str(a["id"]);
    if (!id) return [];
    return [
      {
        id,
        task: str(a["task"]),
        reason: str(a["reason"]) ?? "",
        text: str(a["text"]),
        tone: isTone(a["tone"]) ? a["tone"] : null,
        needsYou: a["needsYou"] === true,
        links: links(a["links"]),
        choices: Array.isArray(a["choices"]) ? a["choices"].filter(isString) : [],
      },
    ];
  });
}

/**
 * Validates the core run state the panel uses; unknown fields (and profile extensions) are
 * ignored, a wrong known field fails.
 */
export function parseStatus(raw: unknown): DeliverStatus | string {
  const value = withLeftOpen(raw);
  if (!isObject(value)) return "the run is not an object";
  const run = str(value["run"]);
  if (!run) return "run is missing";
  const status = value["status"];
  if (!STATUSES.includes(status as RunStatus)) return "status is unknown";
  const updated = value["updated"];
  if (!isString(updated) || Number.isNaN(Date.parse(updated))) return "updated is not a date";
  const host: Record<string, string> = {};
  if (isObject(value["host"]))
    for (const [k, v] of Object.entries(value["host"])) if (isString(v)) host[k] = v;
  const agent = isObject(value["agent"]) ? value["agent"] : {};
  return {
    run,
    status: status as RunStatus,
    outcome: str(value["outcome"]),
    reason: str(value["reason"]),
    text: str(value["text"]),
    subject: subject(value["subject"]),
    progress: progress(value["progress"]),
    tasks: tasks(value["tasks"]),
    finished: finishedTasks(value["finished"]),
    attentions: attentions(value["attentions"]),
    needsYou: value["needsYou"] === true,
    links: links(value["links"]),
    tone: isTone(value["tone"]) ? value["tone"] : "neutral",
    host,
    harness: str(agent["harness"]),
    model: str(agent["model"]),
    events: eventRows(value["events"]),
    accepts: parseAccepts(value["accepts"]),
    commands: parseCommands(value["commands"]),
    updated,
  };
}

/**
 * The key of a card: the repository and the run, qualified by the machine of a remote one, so the
 * same run id (or path) on two machines and this Mac stays three cards.
 */
export const cardKey = (card: Pick<DeliverCard, "root" | "run" | "machine">): string =>
  `${card.machine === undefined ? card.root : qualifyId(card.machine, card.root)}\n${card.run}`;

function card(root: string, status: DeliverStatus | string): DeliverCard {
  return typeof status === "string"
    ? { root, run: "", state: { kind: "invalid", error: status } }
    : { root, run: status.run, state: { kind: "ok", status } };
}

/**
 * A card of `machine`: the machine set, and the terminal its run names qualified like the
 * terminals of the machine's snapshot (`qualifySnapshot`), so it never matches a terminal of this
 * Mac or of another machine.
 */
function onMachine(card: DeliverCard, machine: string): DeliverCard {
  if (card.state.kind !== "ok") return { ...card, machine };
  const { status } = card.state;
  const terminal = status.host["poimen.terminal"];
  const host = terminal
    ? { ...status.host, "poimen.terminal": qualifyId(machine, terminal) }
    : status.host;
  return {
    ...card,
    machine,
    state: { kind: "ok", status: { ...status, host } },
  };
}

/**
 * The cards of a `deliver` event: none for a repository without runs, one per run of its events.
 * With `machine` the repository is on that machine (#692).
 */
export function cardsOf(root: string, read: DeliverRead, machine?: string): DeliverCard[] {
  const cards = localCards(root, read);
  return machine === undefined ? cards : cards.map((c) => onMachine(c, machine));
}

/**
 * The cards as shown: a remote card while its machine is listed, marked `offline` while that
 * machine is not connected (its last known state stays); `states` maps each configured machine to
 * its connection state.
 */
export function withMachines(
  cards: readonly DeliverCard[],
  states: ReadonlyMap<string, string>,
): DeliverCard[] {
  return cards.flatMap((c) => {
    if (c.machine === undefined) return [c];
    const state = states.get(c.machine);
    if (state === undefined) return [];
    const offline = state !== "connected";
    return [c.offline === offline ? c : { ...c, offline }];
  });
}

function localCards(root: string, read: DeliverRead): DeliverCard[] {
  switch (read.kind) {
    case "missing":
      return [];
    case "events": {
      const cards = read.runs.map((run) => card(root, parseStatus(run)));
      if (read.unknownVersion !== undefined && read.unknownVersion !== null)
        cards.push({
          root,
          run: "",
          state: {
            kind: "events-version",
            version: String(read.unknownVersion),
          },
        });
      return cards;
    }
  }
}

/** `running` for over {@link STALE_MS} without an update, and `abandoned`, are `stale`. */
export type RunState = "running" | "stale" | "succeeded" | "failed" | "cancelled";

export function runState(status: DeliverStatus, now: number): RunState {
  if (status.status === "abandoned") return "stale";
  if (status.status === "running")
    return now - Date.parse(status.updated) > STALE_MS ? "stale" : "running";
  return status.outcome === "failed" || status.outcome === "cancelled"
    ? status.outcome
    : "succeeded";
}

/** "just now", "12 min ago", "3 h ago", "2 d ago". */
export function ageText(iso: string, now: number): string {
  const ms = now - Date.parse(iso);
  if (Number.isNaN(ms)) return "";
  const min = Math.floor(Math.max(ms, 0) / 60000);
  if (min < 1) return "just now";
  if (min < 60) return `${min} min ago`;
  const hours = Math.floor(min / 60);
  if (hours < 24) return `${hours} h ago`;
  return `${Math.floor(hours / 24)} d ago`;
}

/** The line under the title: "running, updated 3 min ago", "finished 12 min ago", ... */
export function stateText(status: DeliverStatus, now: number): string {
  const age = ageText(status.updated, now);
  const said = outcomeText(status);
  const why = said ? `: ${said}` : "";
  switch (runState(status, now)) {
    case "running":
      return `running, updated ${age}`;
    case "stale":
      return `stale: no update for ${age.replace(" ago", "")}, the run may have stopped`;
    case "succeeded":
      return `finished ${age}`;
    case "failed":
      return `failed ${age}${why}`;
    case "cancelled":
      return `cancelled ${age}${why}`;
  }
}

/** Progress in percent, 0 to 100. */
export function percent(progress: Pick<Progress, "done" | "total">): number {
  if (progress.total <= 0) return 0;
  return Math.min(100, Math.round((progress.done / progress.total) * 100));
}

/** The words of a progress: "3/9 closed", "1/3". */
export const progressText = (p: Progress): string =>
  `${p.done}/${p.total}${p.label ? ` ${p.label}` : ""}`;

/** Whether the tone of the run asks for a look: warning or danger (never read from text). */
export function needsAttention(status: DeliverStatus): boolean {
  return status.tone === "warning" || status.tone === "danger";
}

/** "implement 2/3", "review": the step name with its position when the writer gave one. */
export function stepText(step: Step): string {
  return step.n !== null && step.total !== null
    ? `${step.name} ${step.n}/${step.total}`
    : step.name;
}

/** `HH:MM` of a date in local time; empty when it is not a valid date. */
function clockOf(date: Date): string {
  if (Number.isNaN(date.getTime())) return "";
  const two = (n: number) => String(n).padStart(2, "0");
  return `${two(date.getHours())}:${two(date.getMinutes())}`;
}

/** `HH:MM` of an ISO timestamp in local time; empty when it is missing or not a date. */
export function clockText(ts: string | null | undefined): string {
  return ts ? clockOf(new Date(ts)) : "";
}

/** The last segment of a path (either separator), without a trailing separator. */
const folderName = (root: string): string =>
  root
    .replace(/[\\/]+$/, "")
    .split(/[\\/]/)
    .pop() ?? "";

/**
 * What a run is called: its subject title, else `<repository folder> · <harness> · <start HH:MM>`
 * (the known parts; the start is the `ts` of the first event), the run id only as the last
 * fallback.
 */
export function runTitle(status: DeliverStatus, root?: string): string {
  if (status.subject?.title) return status.subject.title;
  const parts = [
    root ? folderName(root) : "",
    status.harness ?? "",
    clockText(status.events.find((e) => e.ts)?.ts),
  ].filter((p) => p !== "");
  return parts.length > 0 ? parts.join(" · ") : status.run;
}

/** The compact status bar item. */
export interface BarSummary {
  text: string;
  title: string;
  warning: boolean;
}

/**
 * `▶ M5 7/19` per running run, `▶ n runs` for several; `null` without a running run. A fresh run
 * that ended with a warning or danger tone still shows until it is stale, so a stop is not
 * missed; the warning mark follows the tone.
 */
export function barSummary(cards: readonly DeliverCard[], now: number): BarSummary | null {
  const active: (DeliverStatus & { machine?: string })[] = [];
  for (const c of cards) {
    if (c.state.kind !== "ok") continue;
    const state = runState(c.state.status, now);
    if (
      state === "running" ||
      (state !== "stale" &&
        needsAttention(c.state.status) &&
        now - Date.parse(c.state.status.updated) < STALE_MS)
    )
      active.push(
        c.machine === undefined ? c.state.status : { ...c.state.status, machine: c.machine },
      );
  }
  if (active.length === 0) return null;
  const label = (s: DeliverStatus & { machine?: string }) =>
    `${s.machine ? `${s.machine}: ` : ""}${runTitle(s)}${s.progress ? ` ${s.progress.done}/${s.progress.total}` : ""}`;
  const warning = active.some(needsAttention);
  const title = active
    .map((s) => {
      const t = s.tasks[0];
      const doing = t ? `: ${t.subject.title}${t.step ? ` ${t.step.name}` : ""}` : "";
      return `${label(s)}${doing}${s.needsYou ? " (needs you)" : ""}`;
    })
    .join("\n");
  const text =
    active.length === 1
      ? `${warning ? "⚠" : "▶"} ${label(active[0])}`
      : `${warning ? "⚠" : "▶"} ${active.length} runs`;
  return { text, title, warning };
}

// The Runs view (#584): runs grouped by subject, a timeline of each group's runs.

/** What a run, task or attention says: the human `text` (#622) when present, else `reason`. */
export const outcomeText = (said: { text: string | null; reason: string | null }): string | null =>
  said.text ?? (said.reason || null);

/**
 * The tone of an attention: its own when the run state carries it, else the tone of the
 * `attention` events of the same task when they all agree (the core state has no tone per
 * attention today), else `warning`, so an attention whose tone is unknown is still listed.
 */
export function attentionTone(attention: Attention, status: DeliverStatus): Tone {
  if (attention.tone) return attention.tone;
  const tones = new Set(
    status.events
      .filter((e) => e.type === "attention" && e.task === attention.task)
      .map((e) => e.tone),
  );
  return tones.size === 1 ? [...tones][0]! : "warning";
}

/** Whether an attention belongs in "Attention": it needs the user, or its tone is warning/danger. */
export function isAlert(attention: Attention, status: DeliverStatus): boolean {
  if (attention.needsYou) return true;
  const tone = attentionTone(attention, status);
  return tone === "warning" || tone === "danger";
}

/**
 * When a run started: the `ts` of its first event that is a date; `null` without one (no events,
 * or only malformed `ts`).
 */
export const startedAt = (status: DeliverStatus): string | null =>
  status.events.find((e) => e.ts && !Number.isNaN(Date.parse(e.ts)))?.ts ?? null;

/** A run of a group with the key of its card. */
export interface GroupRun {
  key: string;
  card: DeliverCard;
  status: DeliverStatus;
}

/**
 * The runs of one subject in one repository: key = repository (qualified by its machine) +
 * `subject.kind` + `subject.id`; a run without a subject is a group of its own.
 */
export interface RunGroup {
  key: string;
  root: string;
  machine?: string;
  offline?: boolean;
  subject: Subject | null;
  /** Newest first (by start, then by last update). */
  runs: GroupRun[];
  /** The newest `updated` of its runs, epoch ms. */
  updated: number;
}

const startOf = (status: DeliverStatus): number => Date.parse(startedAt(status) ?? status.updated);

/** The group key of a readable card. */
export function groupKey(card: DeliverCard): string {
  const where = card.machine === undefined ? card.root : qualifyId(card.machine, card.root);
  if (card.state.kind !== "ok") return `${where}\n\n\n${card.run}`;
  const { subject, run } = card.state.status;
  return subject
    ? `${where}\n${subject.kind}\n${subject.id || subject.title}`
    : `${where}\n\n\n${run}`;
}

/** The groups of the readable cards, in the order their first run appeared. */
export function groupRuns(cards: readonly DeliverCard[]): RunGroup[] {
  const groups = new Map<string, RunGroup>();
  for (const card of cards) {
    if (card.state.kind !== "ok") continue;
    const { status } = card.state;
    const key = groupKey(card);
    let group = groups.get(key);
    if (!group) {
      group = {
        key,
        root: card.root,
        ...(card.machine === undefined ? {} : { machine: card.machine }),
        ...(card.offline ? { offline: true } : {}),
        subject: status.subject,
        runs: [],
        updated: 0,
      };
      groups.set(key, group);
    }
    group.runs.push({ key: cardKey(card), card, status });
    group.updated = Math.max(group.updated, Date.parse(status.updated));
  }
  for (const group of groups.values()) {
    group.runs.sort(
      (a, b) =>
        startOf(b.status) - startOf(a.status) ||
        Date.parse(b.status.updated) - Date.parse(a.status.updated),
    );
    // The newest run names the subject (a later run may carry a better title).
    group.subject = group.runs[0]?.status.subject ?? null;
  }
  return [...groups.values()];
}

/** The newest run of a group that is `running` and not stale. */
export const runningRun = (group: RunGroup, now: number): GroupRun | undefined =>
  group.runs.find((r) => runState(r.status, now) === "running");

/** The sections of the view: groups with a running run, and the history; each by last update. */
export interface RunSections {
  running: RunGroup[];
  history: RunGroup[];
}

export function runSections(groups: readonly RunGroup[], now: number): RunSections {
  const byUpdate = [...groups].sort((a, b) => b.updated - a.updated);
  return {
    running: byUpdate.filter((g) => runningRun(g, now)),
    history: byUpdate.filter((g) => !runningRun(g, now)),
  };
}

/** One entry of "Needs you": a `needsYou` attention with its group and run. */
export interface NeedsYouItem {
  key: string;
  group: RunGroup;
  run: GroupRun;
  attention: Attention;
}

/**
 * The `needsYou` attentions of all runs, newest run first; the same task and reason in a group is
 * listed once (the deliver loop asks again in every run).
 */
export function needsYouItems(groups: readonly RunGroup[]): NeedsYouItem[] {
  const seen = new Set<string>();
  const items: NeedsYouItem[] = [];
  for (const group of groups)
    for (const run of group.runs)
      for (const attention of run.status.attentions) {
        if (!attention.needsYou) continue;
        const key = `${group.key}\n${attention.task ?? ""}\n${outcomeText(attention) ?? ""}`;
        if (seen.has(key)) continue;
        seen.add(key);
        items.push({ key, group, run, attention });
      }
  return items;
}

const subjectId = (subject: Subject): string => `${subject.kind}\n${subject.id || subject.title}`;

/** Whether a link is a pull request: its `rel`, or a `/pull/<n>` URL. */
export const isPullLink = (l: Link): boolean =>
  l.rel === "pull-request" || /\/pull\/\d+\/?$/.test(l.url);

/** A task a finished or abandoned run did not finish. */
export interface LeftTask {
  task: OpenTask;
  /** Its last step is `merge`: done but for the merge of its pull request. */
  waiting: boolean;
  /** Its pull request, when it has one. */
  pr: Link | null;
}

/**
 * The open tasks the run at `index` of the group left open: none while it runs (they are open),
 * and none whose subject a later run of the group took up (started or finished), so a task shows
 * once, in its newest run.
 */
export function leftOpen(group: RunGroup, index: number, now: number): LeftTask[] {
  const run = group.runs[index];
  if (!run || runState(run.status, now) === "running") return [];
  const later = new Set(
    group.runs
      .slice(0, index)
      .flatMap((r) => [...r.status.tasks, ...r.status.finished].map((t) => subjectId(t.subject))),
  );
  return run.status.tasks
    .filter((t) => !later.has(subjectId(t.subject)))
    .map((task) => ({
      task,
      waiting: task.step?.name === "merge",
      pr: task.links.find(isPullLink) ?? null,
    }));
}

/** One line of a group's timeline. */
export interface TimelineLine {
  /** `08:00–09:30`, with the date in front when it is not today; `08:00–now` while it runs. */
  span: string;
  /** `running`, `stale`, `abandoned`, or the outcome with its text (`failed: CI stayed red`). */
  outcome: string;
  /** The pull requests the run opened (or linked). */
  prs: Link[];
  skipped: number;
  leftOpen: number;
  waiting: number;
  /** What its `success` and `info` attentions said ("PR opened"). */
  notes: string[];
}

const two = (n: number) => String(n).padStart(2, "0");
const sameDay = (a: Date, b: Date) =>
  a.getFullYear() === b.getFullYear() &&
  a.getMonth() === b.getMonth() &&
  a.getDate() === b.getDate();
const dayText = (d: Date) => `${two(d.getMonth() + 1)}-${two(d.getDate())}`;

/**
 * Start and end of a run in local time (`08:00–09:30`); the date (`11-07 08:00`) in front of a
 * start that is not on the day of `now` and of an end that is not on the day of its start.
 */
export function spanText(status: DeliverStatus, now: number): string {
  const start = new Date(startedAt(status) ?? status.updated);
  const end = new Date(status.updated);
  const at = (d: Date, ref: Date) => `${sameDay(d, ref) ? "" : `${dayText(d)} `}${clockOf(d)}`;
  const from = at(start, new Date(now));
  if (runState(status, now) === "running") return `${from}–now`;
  return `${from}–${at(end, start)}`;
}

/** The words of a run's state in its timeline line. */
function lineOutcome(status: DeliverStatus, now: number): string {
  if (status.status === "abandoned") return "abandoned";
  const state = runState(status, now);
  if (state === "running" || state === "stale") return state;
  const said = outcomeText(status);
  return `${status.outcome ?? state}${said ? `: ${said}` : ""}`;
}

export function timelineLine(group: RunGroup, index: number, now: number): TimelineLine {
  const { status } = group.runs[index]!;
  const prs = new Map<string, Link>();
  for (const l of [
    ...status.links,
    ...status.finished.flatMap((t) => t.links),
    ...status.tasks.flatMap((t) => t.links),
  ])
    if (isPullLink(l) && !prs.has(l.url)) prs.set(l.url, l);
  const left = leftOpen(group, index, now);
  return {
    span: spanText(status, now),
    outcome: lineOutcome(status, now),
    prs: [...prs.values()],
    skipped: status.finished.filter((t) => t.outcome === "skipped").length,
    leftOpen: left.filter((t) => !t.waiting).length,
    waiting: left.filter((t) => t.waiting).length,
    notes: status.attentions
      .filter((a) => !isAlert(a, status))
      .map((a) => outcomeText(a) ?? "")
      .filter((n) => n !== ""),
  };
}

/** The skipped tasks of one reason, folded into a count that opens to the list. */
export interface SkippedFold {
  /** The words of the reason (`blocked`), `no reason` without one. */
  reason: string;
  tasks: FinishedTask[];
}

/** Finished tasks of a run: the ones that ran, and the skipped ones per reason (#782). */
export interface FinishedFolds {
  done: FinishedTask[];
  skipped: SkippedFold[];
}

export function foldFinished(finished: readonly FinishedTask[]): FinishedFolds {
  const done: FinishedTask[] = [];
  const folds = new Map<string, SkippedFold>();
  for (const t of finished) {
    if (t.outcome !== "skipped") {
      done.push(t);
      continue;
    }
    const reason = outcomeText(t) ?? "no reason";
    const fold = folds.get(reason) ?? { reason, tasks: [] };
    fold.tasks.push(t);
    folds.set(reason, fold);
  }
  return { done, skipped: [...folds.values()] };
}
