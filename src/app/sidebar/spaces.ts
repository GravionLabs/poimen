import { agentStep, namedToken } from "../core/agent-step";
import { keptWorktree } from "../core/kept-worktree";
import {
  isWarning,
  paneWarning,
  shortPath,
  stateText,
  validProgress,
  type AgentStatus,
  type BranchPull,
  type ChildRecord,
  type PaneRow,
  type SpaceNode,
  type StateDetails,
  type Terminal,
} from "../core/snapshot";
import { issueChip, issueText, issueTooltip, type IssueChip } from "./issue-chip";
import { prChip, prText, prTooltip, type PrChip } from "./pr-chip";

/** State word shown next to the name; `undefined` while herdr reports no known state. */
export function stateLabel(status: AgentStatus, details?: StateDetails): string | undefined {
  return stateText(status, details);
}

/**
 * Step or title of an agent pane: its step (`agentStep`), else the stripped terminal title.
 * A plain terminal has none: its title is `user@host:~/path`, which herdr does not show. Why its
 * finished worktree stays (#1556) comes before both, also on a plain terminal.
 */
export function paneDetail(row: PaneRow): string | undefined {
  const kept = keptWorktree(row.pane);
  if (kept || !row.agent) return kept;
  return agentStep(row.pane.tokens) || row.pane.terminal_title_stripped?.trim() || undefined;
}

/** Comparison key: parts that differ only by case or whitespace count as the same text. */
const same = (text: string | undefined) => (text ?? "").trim().replace(/\s+/g, " ").toLowerCase();

/**
 * Second line of a pane row: only what the bold name does not already say. The name of an agent
 * row is its title, so the title (and an agent kind equal to the name) is left out.
 */
export function subline(row: PaneRow): string {
  const detail = paneDetail(row);
  const seen = new Set([same(row.name)]);
  return [row.agent, detail]
    .filter((part): part is string => {
      if (!part || seen.has(same(part))) return false;
      seen.add(same(part));
      return true;
    })
    .join(" · ");
}

/** How the sidebar marks a pane: the active tab (strong) or merely an open tab (weak). */
export interface PaneMarks {
  open: boolean;
  active: boolean;
}

export function paneMarks(
  paneId: string,
  openIds: ReadonlySet<string>,
  activeId: string | null,
): PaneMarks {
  return { open: openIds.has(paneId), active: activeId !== null && activeId === paneId };
}

/** Directory and branch every pane of a space shares (what the workspace row shows). */
export interface SpaceContext {
  dir?: string;
  branch?: string;
  worktree: boolean;
  /** The shared branch is the base branch and `showBaseBranch` is off: the token stays empty. */
  hideBranch?: boolean;
  /** Shared `dirty` and `sync` token texts (empty when clean/even or not shared). */
  dirty?: string;
  sync?: string;
  /** The pull request every pane of the space shares. */
  pr?: BranchPull;
  /** The newest notification text of the space's agents. */
  notification?: string;
}

/** Newest notification text among the panes of a space (`undefined` when none has one). */
export function newestNotification(rows: readonly PaneRow[]): string | undefined {
  let best: { text: string; at: number } | undefined;
  for (const { pane } of rows) {
    const text = pane.agent_message?.trim();
    if (!text) continue;
    const at = pane.agent_message_at ?? 0;
    if (!best || at > best.at) best = { text, at };
  }
  return best?.text;
}

/** `●3` for three changed or untracked files; empty when clean or unknown. */
export function dirtyText(dirty: number | undefined): string {
  return dirty ? `●${dirty}` : "";
}

/** `↑2 ↓1`; empty when even, without upstream or unknown. */
export function syncText(ahead: number | undefined, behind: number | undefined): string {
  return [ahead ? `↑${ahead}` : "", behind ? `↓${behind}` : ""].filter(Boolean).join(" ");
}

export function spaceContext(space: SpaceNode, showBaseBranch = false): SpaceContext {
  const [first, ...rest] = space.rows;
  if (!first) return { worktree: false };
  const same = <K extends "dir" | "branch">(key: K) =>
    first[key] !== undefined && rest.every((r) => r[key] === first[key]) ? first[key] : undefined;
  const sharedText = (text: (r: PaneRow) => string) =>
    rest.every((r) => text(r) === text(first)) ? text(first) : "";
  const branch = same("branch");
  return {
    dir: same("dir"),
    branch,
    worktree: branch !== undefined && first.worktree,
    hideBranch:
      !showBaseBranch &&
      branch !== undefined &&
      !first.worktree &&
      space.rows.every((r) => r.onBase === true),
    dirty: sharedText((r) => dirtyText(r.dirty)),
    sync: sharedText((r) => syncText(r.ahead, r.behind)),
    pr: rest.every((r) => r.pr?.url === first.pr?.url) ? first.pr : undefined,
    notification: newestNotification(space.rows),
  };
}

/**
 * Path and branch rule (herdr layout): the workspace row shows the shared branch and path once;
 * a pane row shows a branch or path only when it differs from that, and only on its second line.
 */
export function paneMeta(row: PaneRow, ctx: SpaceContext): string {
  const parts: string[] = [];
  if (row.branch && row.branch !== ctx.branch) {
    parts.push((row.worktree ? "wt " : "") + row.branch);
  }
  if (row.dir && row.dir !== ctx.dir) parts.push(shortPath(row.dir));
  return parts.join(" · ");
}

/** Text under the workspace name: shared branch and path. */
export function spaceMeta(ctx: SpaceContext): string {
  const parts: string[] = [];
  if (ctx.branch) parts.push((ctx.worktree ? "wt " : "") + ctx.branch);
  if (ctx.dir) parts.push(shortPath(ctx.dir));
  return parts.join(" · ");
}

/** Second (and last) line of a pane row: agent kind and title, then a differing branch or path. */
export function paneLine2(row: PaneRow, ctx: SpaceContext): string {
  return [subline(row), paneMeta(row, ctx)].filter(Boolean).join(" · ");
}

const STATUS_RANK: Record<AgentStatus, number> = {
  error: 5,
  blocked: 4,
  working: 3,
  done: 2,
  idle: 1,
  unknown: 0,
};

/** Aggregate state of a workspace: the highest ranked of herdr's own value and its panes. */
export function aggregateStatus(space: SpaceNode): AgentStatus {
  return [space.workspace.agent_status, ...space.rows.map((r) => r.pane.agent_status)].reduce(
    (best, s) => ((STATUS_RANK[s] ?? 0) > (STATUS_RANK[best] ?? 0) ? s : best),
  );
}

/**
 * The details of a space row's state word: the progress of the first pane that has the space's
 * aggregate status and reports one (`working 40%`), and the kind of the first block.
 */
export function spaceDetails(space: SpaceNode, status: AgentStatus): StateDetails {
  const rows = space.rows.filter((r) => r.pane.agent_status === status);
  return {
    kind: rows.find((r) => r.pane.agent_kind)?.pane.agent_kind,
    progress: rows.map((r) => validProgress(r.pane.agent_progress)).find((p) => p !== undefined),
  };
}

/** `340 MB` or `1.2 GB` for resident bytes (#971); empty when unknown. */
export function memoryText(bytes: number | undefined): string | undefined {
  if (bytes === undefined) return undefined;
  const mb = bytes / 1024 / 1024;
  return mb >= 1000 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.max(1, Math.round(mb))} MB`;
}

const MEMORY_TIPS = {
  pss: "Memory (PSS): shared pages split among the processes",
  rss: "Memory (RSS): shared pages counted in each process",
  mixed: "Memory (PSS and RSS): some terminals report RSS",
} as const;

/**
 * Tooltip of the `memory` token (#1606): what the value measures, from the `memory_kind` of the
 * panes that report memory (absent means `rss`, an older server); empty when none does.
 */
export function memoryTip(panes: readonly Terminal[]): string | undefined {
  const kinds = new Set(
    panes.filter((p) => p.memory_bytes !== undefined).map((p) => p.memory_kind ?? "rss"),
  );
  if (kinds.size === 0) return undefined;
  return kinds.size > 1 ? MEMORY_TIPS.mixed : MEMORY_TIPS[[...kinds][0]];
}

/** The memory of all terminals of a space that report one; `undefined` when none does. */
export function spaceMemory(space: SpaceNode | undefined): number | undefined {
  const known = (space?.rows ?? []).flatMap((r) => r.pane.memory_bytes ?? []);
  return known.length ? known.reduce((a, b) => a + b, 0) : undefined;
}

/** `12% CPU` for the load of a process tree in percent of one core (#1607); empty when unknown. */
export function cpuText(percent: number | undefined): string | undefined {
  return percent === undefined ? undefined : `${Math.round(percent)}% CPU`;
}

/** The CPU load of all terminals of a space that report one; `undefined` when none does. */
export function spaceCpu(space: SpaceNode | undefined): number | undefined {
  const known = (space?.rows ?? []).flatMap((r) => r.pane.cpu_percent ?? []);
  return known.length ? known.reduce((a, b) => a + b, 0) : undefined;
}

/** Row types whose layout the user configures (`sidebar.rows`). */
export type RowType = "workspace" | "agent" | "terminal";

/** A token on a row line, with optional emphasis. */
export interface TokenSpec {
  token: string;
  bold?: boolean;
  dim?: boolean;
}

/** Lines of a row, each a list of tokens. */
export type RowLines = TokenSpec[][];

export type SidebarRows = Record<RowType, RowLines>;

const line = (...tokens: string[]): TokenSpec[] => tokens.map((token) => ({ token }));

/**
 * The default rows. The workspace lines are the header of a card (dot, name, state text for the
 * states that need a word) and its details line (branch, directory, markers, #1075); a user's own
 * `sidebar.rows.workspace` replaces them.
 */
export const DEFAULT_SIDEBAR_ROWS: SidebarRows = {
  workspace: [
    line("state_icon", "name", "state_text"),
    line("branch", "dir", "dirty", "sync", "issue", "pr", "memory", "cpu"),
  ],
  agent: [
    line("state_icon", "name", "state_text"),
    line("agent", "title", "started_by", "branch", "dir", "memory", "cpu"),
  ],
  terminal: [
    line("state_icon", "name", "state_text"),
    line("agent", "title", "started_by", "branch", "dir", "memory", "cpu"),
  ],
};

/** Built-in token names (besides `$<name>`). */
export const ROW_TOKENS = [
  "state_icon",
  "name",
  "state_text",
  "agent",
  "title",
  "branch",
  "dirty",
  "sync",
  "issue",
  "pr",
  "notification",
  "dir",
  "tab",
  "started_by",
  "memory",
  "cpu",
] as const;

/** Whether `name` is a built-in token or `$<name>` with a herdr token name. */
export function isRowToken(name: string): boolean {
  return (ROW_TOKENS as readonly string[]).includes(name) || /^\$\S+$/.test(name);
}

/** One rendered piece of a row line; `kind` selects the element and its status classes. */
export interface Segment {
  kind: "dot" | "name" | "state" | "text";
  text: string;
  status: AgentStatus;
  /** A dot of a paused agent (#1512): it does not spin. */
  paused?: boolean;
  /** `done` with the tone `warning` (#1152): the dot is drawn as a warning and has a text alternative. */
  warning?: boolean;
  bold: boolean;
  dim: boolean;
  /** Preceded by another text value on the line: shown after a " · ". */
  sep: boolean;
  /** `pr` token: the pull request to open on a click; `tip`: tooltip (`pr`, `notification`, `memory`). */
  url?: string;
  tip?: string;
  /** `pr` token: icon, check tint and accessible name of the chip. */
  pull?: PrChip;
  /** `issue` token: the accessible name of the chip. */
  issue?: IssueChip;
  /** A repository line of a multi-repo space (#1439): the repository's name. */
  repo?: string;
  /** `memory` and `cpu` tokens of a terminal row: the terminal whose processes and peak the row's activity button opens (#1611, #1792). */
  terminalId?: string;
  /** The token that made the segment (`branch`, `dir`, `dirty`, …); absent for `state_icon`. */
  token?: string;
}

export type Line = Segment[];

/**
 * Renders the configured lines of a row. Empty values are skipped, and so is a value equal to an
 * earlier one on the row (the name counts as shown). On a pane row `branch` and `dir` show only
 * when they differ from the workspace; on the workspace row they are the shared values.
 */
export function renderRow(
  rowType: RowType,
  lines: RowLines,
  subject: SpaceNode | PaneRow,
  ctx: SpaceContext,
): Line[] {
  const pane = rowType === "workspace" ? undefined : (subject as PaneRow);
  const space = rowType === "workspace" ? (subject as SpaceNode) : undefined;
  const status: AgentStatus = pane
    ? pane.pane.agent_status
    : space
      ? aggregateStatus(space)
      : "unknown";
  const warning = pane
    ? paneWarning(pane.pane)
    : space !== undefined && status === "done" && space.rows.some((r) => paneWarning(r.pane));
  const name = pane ? pane.name : (space?.workspace.label ?? "");
  const branchText = (branch: string, worktree: boolean) => (worktree ? "wt " : "") + branch;
  const value = (token: string): string | undefined => {
    switch (token) {
      case "name":
        return name;
      case "state_text":
        if (pane?.pane.paused) return "paused";
        if (pane?.pane.hibernated) return pane.pane.ended ? "ended, can resume" : "hibernated";
        return stateLabel(
          status,
          pane
            ? {
                kind: pane.pane.agent_kind,
                progress: pane.pane.agent_progress,
                tone: pane.pane.agent_tone,
              }
            : space
              ? { ...spaceDetails(space, status), tone: warning ? "warning" : undefined }
              : undefined,
        );
      case "agent":
        return pane?.agent;
      case "title":
        return pane ? paneDetail(pane) : undefined;
      case "tab":
        return pane?.tab;
      case "memory":
        return memoryText(pane ? pane.pane.memory_bytes : spaceMemory(space));
      case "cpu":
        return cpuText(pane ? pane.pane.cpu_percent : spaceCpu(space));
      case "started_by":
        return pane?.startedBy ? `↳ ${pane.startedBy}` : undefined;
      case "notification":
        return pane ? pane.pane.agent_message : ctx.notification;
      case "branch":
        if (!pane) {
          return ctx.branch && !ctx.hideBranch
            ? branchText(ctx.branch, ctx.worktree && !space?.parent)
            : undefined;
        }
        return pane.branch && pane.branch !== ctx.branch
          ? branchText(pane.branch, pane.worktree)
          : undefined;
      case "dirty": {
        const text = pane ? dirtyText(pane.dirty) : (ctx.dirty ?? "");
        return pane && text === (ctx.dirty ?? "") ? undefined : text;
      }
      case "sync": {
        const text = pane ? syncText(pane.ahead, pane.behind) : (ctx.sync ?? "");
        return pane && text === (ctx.sync ?? "") ? undefined : text;
      }
      case "dir":
        if (!pane) return ctx.dir ? shortPath(ctx.dir) : undefined;
        return pane.dir && pane.dir !== ctx.dir ? shortPath(pane.dir) : undefined;
      default:
        return token.startsWith("$") ? namedToken(pane?.pane.tokens, token.slice(1)) : undefined;
    }
  };
  const seen = new Set([same(name)]);
  // A worker started by a lead (#1575) shows its header line only; the rest is in its tooltip.
  const shown = pane?.pane.started_by ? lines.slice(0, 1) : lines;
  return shown
    .map((spec) => {
      const out: Line = [];
      for (const { token, bold, dim } of spec) {
        const base = { status, warning, bold: bold === true, dim: dim === true };
        if (token === "state_icon") {
          const paused = pane?.pane.paused ? true : undefined;
          out.push({ ...base, kind: "dot", text: "", sep: false, paused });
          continue;
        }
        if (token === "issue") {
          const issue = space?.workspace.issue;
          if (!issue) continue;
          out.push({
            ...base,
            kind: "text",
            text: issueText(issue),
            token,
            sep: out.at(-1)?.kind === "text",
            url: issue.url,
            tip: issueTooltip(issue),
            issue: issueChip(issue),
          });
          continue;
        }
        if (token === "pr") {
          const pr = pane ? (pane.pr?.url !== ctx.pr?.url ? pane.pr : undefined) : ctx.pr;
          if (!pr) continue;
          const text = prText(pr);
          if (seen.has(same(text))) continue;
          seen.add(same(text));
          out.push({
            ...base,
            dim: base.dim || pr.isDraft,
            kind: "text",
            text,
            token,
            sep: out.at(-1)?.kind === "text",
            url: pr.url,
            tip: prTooltip(pr),
            pull: prChip(pr),
          });
          continue;
        }
        const text = value(token)?.trim();
        if (!text) continue;
        if (token === "name") {
          out.push({ ...base, kind: "name", text, sep: false, token });
          continue;
        }
        if (token === "state_text") {
          out.push({ ...base, kind: "state", text, sep: false });
          continue;
        }
        if (seen.has(same(text))) continue;
        seen.add(same(text));
        out.push({
          ...base,
          kind: "text",
          text,
          token,
          sep: out.at(-1)?.kind === "text",
          ...(token === "notification" && { tip: text }),
          ...(token === "dir" && { tip: dirPath(pane, ctx) }),
          ...((token === "memory" || token === "cpu") &&
            pane && { terminalId: pane.pane.terminal_id }),
          ...(token === "memory" && {
            tip: memoryTip(pane ? [pane.pane] : (space?.rows ?? []).map((r) => r.pane)),
          }),
        });
      }
      return out;
    })
    .filter((l) => l.some((s) => s.kind !== "dot"))
    .concat(space ? repoLines(space, status) : []);
}

/**
 * One line per repository of a multi-repo space (#1439): its name, branch, dirty and sync state
 * and the chip of its pull request. A single-repo space has none.
 */
export function repoLines(space: SpaceNode, status: AgentStatus): Line[] {
  return (space.repoStates ?? []).map((state) => {
    const name = state.repo.repo;
    const base = { status, bold: false, dim: false, repo: name };
    const line: Line = [{ ...base, kind: "text", text: name, sep: false, token: "repo" }];
    const parts: [string, string | undefined][] = [
      ["branch", state.branch],
      ["dirty", dirtyText(state.dirty)],
      ["sync", syncText(state.ahead, state.behind)],
    ];
    for (const [token, text] of parts) {
      if (text) line.push({ ...base, kind: "text", text, token, sep: true });
    }
    if (state.pr) {
      line.push({
        ...base,
        dim: state.pr.isDraft,
        kind: "text",
        text: prText(state.pr),
        token: "pr",
        sep: true,
        url: state.pr.url,
        tip: prTooltip(state.pr, name),
        pull: prChip(state.pr, name),
      });
    }
    return line;
  });
}

function dirPath(pane: PaneRow | undefined, ctx: SpaceContext): string | undefined {
  return pane ? pane.dir : ctx.dir;
}

/** More child records than this are folded into one summary line until the user opens them. */
export const RECORDS_SHOWN = 4;

/** One child record as a row below its terminal. */
export interface RecordRow {
  id: string;
  /** Nesting level: the number of `/` in the id. */
  depth: number;
  status: AgentStatus;
  /** `done` with the tone `warning` (#1152). */
  warning: boolean;
  /** The record's title, else the last segment of its id. */
  name: string;
  state: string | undefined;
  message?: string;
}

/** The records of `pane` as rows: ordered by id, so a parent comes right before its children. */
export function recordRows(pane: Terminal): RecordRow[] {
  return [...(pane.records ?? [])]
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
    .map((r) => {
      const name = r.title || r.id.slice(r.id.lastIndexOf("/") + 1);
      return {
        id: r.id,
        depth: r.id.split("/").length - 1,
        status: r.status,
        warning: isWarning(r.status, r.tone),
        name,
        state: stateLabel(r.status, { kind: r.kind, progress: r.progress, tone: r.tone }),
        message: r.message && same(r.message) !== same(name) ? r.message : undefined,
      };
    });
}

/** `5 records · 1 error · 2 working` for the folded line. */
export function recordsSummary(records: readonly ChildRecord[]): string {
  const parts = [`${records.length} records`];
  for (const status of ["error", "blocked", "working"] as const) {
    const n = records.filter((r) => r.status === status).length;
    if (n) parts.push(`${n} ${status}`);
  }
  return parts.join(" · ");
}

export const rowType = (row: PaneRow): RowType => (row.agent ? "agent" : "terminal");

/** Texts of the shown tokens of a space and one of its panes: what the filter matches. */
export function filterValues(
  space: SpaceNode,
  row: PaneRow,
  rows: SidebarRows,
  showBase = false,
): string[] {
  const ctx = spaceContext(space, showBase);
  const texts = (lines: Line[]) => lines.flatMap((l) => l.map((s) => s.text));
  return [
    ...texts(renderRow(rowType(row), rows[rowType(row)], row, ctx)),
    ...texts(renderRow("workspace", rows.workspace, space, ctx)),
  ];
}
