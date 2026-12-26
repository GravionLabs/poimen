import { Injectable, computed, inject, signal } from "@angular/core";
import type { ProjectItems, WorkItem } from "../github/azure-work-items";
import type { GhError } from "../github/pulls";
import { DEFAULT_LEADING_LABELS, LeadingLabels } from "../github/leading-labels";
import { Machines } from "../core/machines";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import type { TaskMode, TaskModes } from "../core/task-modes";

/**
 * A row of the picker: an open issue as `task_issues` returns it (`OpenIssue` of `github.rs`), or
 * an Azure DevOps work item (the type as `level`, the state as the only label).
 */
export interface PickIssue {
  number: number;
  title: string;
  /** The leading label (`github.leadingLabels`), null without one. */
  level: string | null;
  labels: string[];
  assignees: string[];
  url: string;
}

/**
 * What the dialog returns. `title` is null for a number typed by hand, and so is `url` for a typed
 * issue number; a typed work item id has its address. `machine` is a machine name, absent for this
 * Mac.
 */
export interface TaskChoice {
  machine?: string;
  number: number;
  title: string | null;
  url: string | null;
  mode: string;
}

/** Markers shown next to an issue; they never hide it. */
export function markers(issue: Pick<PickIssue, "labels" | "assignees">): string[] {
  const out = ["needs-refinement", "needs-decision"]
    .filter((m) => issue.labels.includes(m))
    .map((m) => `[${m}]`);
  return [...out, ...issue.assignees.map((a) => `[@${a}]`)];
}

function fromWorkItem(item: WorkItem): PickIssue {
  return {
    number: item.id,
    title: item.title,
    level: item.type || null,
    labels: [item.state],
    assignees: item.assignee ? [item.assignee] : [],
    url: item.url,
  };
}

/** Issues matching the text (title, labels, or the number as `12` / `#12`) and the level. */
export function filterIssues(
  issues: readonly PickIssue[],
  text: string,
  level: PickIssue["level"],
): PickIssue[] {
  const q = text.trim().toLowerCase().replace(/^#/, "");
  return issues.filter(
    (i) =>
      (!level || i.level?.toLowerCase() === level.toLowerCase()) &&
      (!q ||
        String(i.number).includes(q) ||
        i.title.toLowerCase().includes(q) ||
        i.labels.some((l) => l.toLowerCase().includes(q))),
  );
}

/**
 * The task picker: lists the open issues of a directory's repository, or for an Azure DevOps
 * `origin` the open work items of the current iteration, and returns the choice.
 */
@Injectable({ providedIn: "root" })
export class TaskPicker {
  private readonly bridge = inject(TauriBridge);
  private readonly machineList = inject(Machines);
  private readonly ui = inject(UiState);
  private readonly leading = inject(LeadingLabels);
  private resolve: ((choice: TaskChoice | null) => void) | null = null;
  private dir = "";
  /** Counts the loads, so that a late answer of an earlier one changes nothing. */
  private loads = 0;
  /** What the id of a typed work item is appended to. */
  private itemUrl: string | null = null;

  readonly isOpen = signal(false);
  readonly loading = signal(false);
  readonly issues = signal<PickIssue[]>([]);
  readonly error = signal<GhError | null>(null);
  /** What the list holds. */
  readonly kind = signal<"issue" | "work-item">("issue");
  /** Why the work item list is missing or cut. */
  readonly notice = signal<string | null>(null);
  readonly modes = signal<TaskMode[]>([]);
  readonly mode = signal(0);
  readonly query = signal("");
  readonly level = signal<PickIssue["level"]>(null);
  /** The level filters: the leading labels of the repository, in list order. */
  readonly levels = signal<readonly string[]>(DEFAULT_LEADING_LABELS.map((l) => l.name));
  readonly index = signal(0);

  /** The machine to run on: a connected machine's name, `null` for this Mac. */
  readonly machine = signal<string | null>(null);
  /** The machines a task can start on: the connected ones (this Mac is always there). */
  readonly machines = computed(() =>
    this.machineList
      .machines()
      .filter((m) => m.state === "connected")
      .map((m) => m.name),
  );

  readonly visible = computed(() => filterIssues(this.issues(), this.query(), this.level()));
  readonly activeIssue = computed(() => this.visible()[this.index()] ?? null);
  readonly modeName = computed(() => this.modes()[this.mode()]?.name ?? "");
  /** A number typed by hand that no listed issue has: usable even when the list is unavailable. */
  readonly typedNumber = computed(() => {
    const m = /^#?(\d+)$/.exec(this.query().trim());
    const n = m ? Number(m[1]) : 0;
    return n > 0 && !this.issues().some((i) => i.number === n) ? n : null;
  });

  /** Opens the dialog for the repository of `dir` (with issue `preselect` highlighted); resolves with the choice, null when cancelled. */
  async open(dir: string, preselect?: number): Promise<TaskChoice | null> {
    this.cancel();
    this.dir = dir;
    const last = this.ui.taskMachine()[dir];
    this.machine.set(last && this.machines().includes(last) ? last : null);
    this.query.set("");
    this.level.set(null);
    this.index.set(0);
    this.issues.set([]);
    this.error.set(null);
    this.kind.set("issue");
    this.notice.set(null);
    this.itemUrl = null;
    this.levels.set(DEFAULT_LEADING_LABELS.map((l) => l.name));
    this.loading.set(true);
    this.isOpen.set(true);
    const result = new Promise<TaskChoice | null>((r) => (this.resolve = r));
    void this.load(dir, preselect);
    return result;
  }

  private async load(dir: string, preselect?: number): Promise<void> {
    const load = ++this.loads;
    const [issues, work, modes, leading] = await Promise.allSettled([
      this.bridge.invoke<PickIssue[]>("task_issues", { dir }),
      this.bridge.invoke<{ projects: ProjectItems[] }>("azure_work_items", {
        dirs: [dir],
      }),
      this.bridge.invoke<TaskModes>("get_task_modes", { dir }),
      this.leading.load(dir),
    ]);
    if (!this.isOpen() || load !== this.loads) return;
    const project = work.status === "fulfilled" ? work.value?.projects[0] : undefined;
    if (project) this.showWorkItems(project);
    else {
      if (leading.status === "fulfilled") this.levels.set(leading.value.map((l) => l.name));
      if (issues.status === "fulfilled") this.issues.set(issues.value ?? []);
      else this.error.set(toGhError(issues.reason));
    }
    this.modes.set(modes.status === "fulfilled" ? (modes.value?.modes ?? []) : []);
    this.mode.set(0);
    if (preselect) this.select(preselect);
    this.loading.set(false);
  }

  private showWorkItems(project: ProjectItems): void {
    this.kind.set("work-item");
    this.itemUrl = project.itemUrl;
    this.level.set(null);
    const items = project.status === "ok" ? project.items : [];
    this.issues.set(items.map(fromWorkItem));
    this.levels.set([...new Set(items.map((i) => i.type).filter(Boolean))]);
    this.notice.set(workItemNotice(project));
  }

  /** Highlights the listed issue `nr`; one the list lacks is put in the filter as a typed number. */
  private select(nr: number): void {
    const at = this.visible().findIndex((i) => i.number === nr);
    if (at >= 0) this.index.set(at);
    else this.query.set(String(nr));
  }

  setQuery(text: string): void {
    this.query.set(text);
    this.index.set(0);
  }

  setLevel(level: PickIssue["level"]): void {
    this.level.set(this.level() === level ? null : level);
    this.index.set(0);
  }

  move(delta: number): void {
    const n = this.visible().length;
    if (n > 0) this.index.set((this.index() + delta + n) % n);
  }

  setMachine(name: string | null): void {
    this.machine.set(name && this.machines().includes(name) ? name : null);
  }

  toggleMode(): void {
    const n = this.modes().length;
    if (n > 0) this.mode.set((this.mode() + 1) % n);
  }

  /** Picks `issue`, else the highlighted issue, else the typed number. */
  confirm(issue: PickIssue | null = this.activeIssue()): void {
    // Neither the modes nor the address of a typed work item id are known yet.
    if (this.loading()) return;
    const mode = this.modeName();
    const typed = this.typedNumber();
    // A work item cannot run on a machine.
    const onMachine = this.kind() === "issue";
    const machine = onMachine ? this.machine() : null;
    const where = machine ? { machine } : {};
    let choice: TaskChoice | null = null;
    if (issue)
      choice = {
        number: issue.number,
        title: issue.title,
        url: issue.url,
        mode,
        ...where,
      };
    else if (typed) {
      const url = this.itemUrl && `${this.itemUrl}${typed}`;
      choice = { number: typed, title: null, url, mode, ...where };
    }
    if (!choice) return;
    if (onMachine) this.ui.setTaskMachine(this.dir, machine);
    this.finish(choice);
  }

  cancel(): void {
    this.finish(null);
  }

  private finish(choice: TaskChoice | null): void {
    const resolve = this.resolve;
    this.resolve = null;
    this.isOpen.set(false);
    this.loading.set(false);
    resolve?.(choice);
  }
}

/** The reason line of a work item list that is missing or cut, null for a complete one. */
function workItemNotice(project: ProjectItems): string | null {
  const typed = "You can still type a work item id.";
  switch (project.status) {
    case "error":
      return `${project.message} ${typed}`;
    case "no-iteration":
      return `The team ${project.team} has no current iteration. Set one for the team in Azure DevOps. ${typed}`;
    case "ok":
      return project.truncated
        ? "Only the first 200 work items are listed. You can still type the id of another one."
        : null;
  }
}

/** The error of a failed `gh` read; anything else becomes its text. */
export function toGhError(reason: unknown): GhError {
  if (reason && typeof reason === "object" && "kind" in reason) return reason as GhError;
  return { kind: "other", message: String(reason) };
}

/** The reason line for a failed list, with the hint that fixes it. */
export function errorText(error: GhError): string {
  switch (error.kind) {
    case "gh-missing":
      return "The GitHub CLI (gh) is not installed.";
    case "not-logged-in":
      return error.host
        ? `Not logged in to ${error.host}. Run \`gh auth login --hostname ${error.host}\`.`
        : "Not logged in to GitHub. Run `gh auth login`.";
    case "offline":
      return "GitHub is not reachable (offline?).";
    case "rate-limited":
      return "GitHub rate limit reached.";
    case "not-found":
      return "Repository not found on GitHub.";
    default:
      return error.message;
  }
}
