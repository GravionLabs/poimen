import { Injectable, computed, inject, signal } from "@angular/core";
import type { HxTreeNode } from "@gravionlabs/helix-ui";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { azureErrors, type AzError } from "./azure-pulls";
import { GithubFilter } from "./github-filter";
import { GithubIssues } from "./issues";
import { GithubPulls, REFRESH_MIN_MS } from "./pulls";
import { queuedRead } from "./queued-read";

/** `WorkItem` of `azure_work_items.rs`. */
export interface WorkItem {
  id: number;
  type: string;
  title: string;
  state: string;
  assignee: string | null;
  parent: number | null;
  mine: boolean;
  url: string;
}

/** One project (`organization/project`) with its known repositories. */
export type ProjectItems = {
  project: string;
  repos: string[];
  /** The repository root of each of `repos`, in the same order. */
  roots: string[];
  /** The address of a work item of the project without its id. */
  itemUrl: string;
} & (
  | { status: "ok"; items: WorkItem[]; truncated: boolean }
  | { status: "no-iteration"; team: string }
  | { status: "error"; error: AzError; message: string }
);

/** What the section shows of one project. */
export interface WorkItemGroup {
  project: string;
  /** Set when the team has no current iteration. */
  team: string | null;
  count: number;
  nodes: WorkItemNode[];
  empty: string | null;
  truncated: boolean;
  /** Where the menu of a row runs; `null` when the project has several and no filter names one. */
  root: string | null;
  /** The ids another item of the project's list has as parent, filtered or not. */
  parents: ReadonlySet<number>;
}

export interface WorkItemRow {
  item: WorkItem;
  depth: number;
}

export type WorkItemNode = HxTreeNode<WorkItem>;

/** The rows as expanded `hx-tree` nodes; the label is the title. */
export function workItemNodes(rows: readonly WorkItemRow[]): WorkItemNode[] {
  const roots: WorkItemNode[] = [];
  const path: WorkItemNode[] = [];
  for (const { item, depth } of rows) {
    const node = {
      key: String(item.id),
      label: item.title,
      data: item,
      expanded: true,
    };
    path.length = depth;
    const parent: WorkItemNode | undefined = path[depth - 1];
    if (parent) (parent.children ??= []).push(node);
    else roots.push(node);
    path.push(node);
  }
  return roots;
}

/**
 * The items as a tree by parent, flattened depth-first. An item whose parent is not in the list is
 * a root. Items of a parent cycle have no root; the first of them becomes one.
 */
export function workItemRows(items: readonly WorkItem[]): WorkItemRow[] {
  const ids = new Set(items.map((i) => i.id));
  const children = new Map<number, WorkItem[]>();
  const roots: WorkItem[] = [];
  for (const item of items) {
    if (item.parent === null || !ids.has(item.parent)) {
      roots.push(item);
    } else {
      children.set(item.parent, [...(children.get(item.parent) ?? []), item]);
    }
  }
  const rows: WorkItemRow[] = [];
  const seen = new Set<number>();
  const add = (item: WorkItem, depth: number) => {
    if (seen.has(item.id)) return;
    seen.add(item.id);
    rows.push({ item, depth });
    for (const child of children.get(item.id) ?? []) add(child, depth + 1);
  };
  for (const root of roots) add(root, 0);
  for (const item of items) add(item, 0);
  return rows;
}

/** The matching items and their ancestors, as the issue tree keeps them. */
export function filterWorkItems(
  items: readonly WorkItem[],
  filter: { mine: boolean; text: string },
): WorkItem[] {
  const text = filter.text.trim().toLowerCase().replace(/^#/, "");
  if (!filter.mine && !text) return [...items];
  const byId = new Map(items.map((i) => [i.id, i]));
  const keep = new Set<number>();
  for (const item of items) {
    if (filter.mine && !item.mine) continue;
    if (text && !item.title.toLowerCase().includes(text) && !String(item.id).includes(text))
      continue;
    for (let at: WorkItem | undefined = item; at && !keep.has(at.id);) {
      keep.add(at.id);
      at = at.parent === null ? undefined : byId.get(at.parent);
    }
  }
  return items.filter((i) => keep.has(i.id));
}

/**
 * The open work items of the current iteration of the known Azure DevOps projects
 * (`azure_work_items`, #1848). poimen changes nothing on Azure DevOps; text and repository filter are those of the issues.
 */
@Injectable({ providedIn: "root" })
export class AzureWorkItems {
  private readonly bridge = inject(TauriBridge);
  private readonly pulls = inject(GithubPulls);
  private readonly issues = inject(GithubIssues);
  private readonly filter = inject(GithubFilter);
  private readonly ui = inject(UiState);

  private readonly _projects = signal<ProjectItems[] | null>(null);
  private readonly _loading = signal(false);
  private readonly _failed = signal(false);
  private last = 0;

  readonly mine = signal(false);
  readonly loading = this._loading.asReadonly();
  /** The first read runs: there is nothing to show yet. */
  readonly pending = computed(() => this._loading() && this._projects() === null);
  /** The command itself failed; per-project errors are in `errors`. */
  readonly failed = this._failed.asReadonly();
  readonly known = computed(() => (this._projects()?.length ?? 0) > 0);
  readonly errors = computed(() =>
    azureErrors((this._projects() ?? []).map((p) => ({ ...p, repo: p.project }))),
  );

  /** The projects of the repository filter; their origins may spell it differently. */
  private readonly shown = computed(() => {
    const repo = this.filter.repo()?.toLowerCase() ?? null;
    return (this._projects() ?? []).filter(
      (p) => repo === null || p.repos.some((r) => r.toLowerCase() === repo),
    );
  });
  /** The projects whose list was cut; the section names them when no group is left. */
  readonly cut = computed(() =>
    this.shown().flatMap((p) => (p.status === "ok" && p.truncated ? [p.project] : [])),
  );

  /** The repository roots of all projects, for their agent actions and task worktrees. */
  readonly roots = computed(() => (this._projects() ?? []).flatMap((p) => p.roots));

  /** The repository of the filter when it is one of the project, else the project's only one. */
  private rootOf(project: ProjectItems): string | null {
    const repo = this.filter.repo()?.toLowerCase();
    const at = project.repos.findIndex((r) => r.toLowerCase() === repo);
    if (at >= 0) return project.roots[at] ?? null;
    return project.repos.length === 1 ? (project.roots[0] ?? null) : null;
  }

  readonly groups = computed<WorkItemGroup[]>(() => {
    const filter = { mine: this.mine(), text: this.issues.text() };
    const filtered = filter.mine || filter.text.trim() !== "";
    return this.shown().flatMap<WorkItemGroup>((p) => {
      if (p.status === "error") return [];
      const root = this.rootOf(p);
      if (p.status === "no-iteration") {
        return [
          {
            project: p.project,
            team: p.team,
            count: 0,
            nodes: [],
            empty: null,
            truncated: false,
            root,
            parents: new Set<number>(),
          },
        ];
      }
      const rows = workItemRows(filterWorkItems(p.items, filter));
      // As for issues: a filter that leaves nothing hides the group.
      if (!rows.length && filtered && !this.ui.githubShowEmpty()) return [];
      const empty = rows.length
        ? null
        : p.items.length
          ? 'No work items match. Change the search or turn off "Assigned to me".'
          : "The current iteration has no open work items. Add some to it in Azure DevOps.";
      const nodes = workItemNodes(rows);
      return [
        {
          project: p.project,
          team: null,
          count: rows.length,
          nodes,
          empty,
          truncated: p.truncated,
          root,
          parents: new Set(
            p.items.flatMap((i) => (i.parent === null || i.parent === i.id ? [] : [i.parent])),
          ),
        },
      ];
    });
  });
  readonly count = computed(() => this.groups().reduce((n, g) => n + g.count, 0));

  /** As `GithubPulls.load`: one read at a time, and unless `force` not within 30 s. */
  async load(force = true): Promise<void> {
    if (!force && Date.now() - this.last < REFRESH_MIN_MS) return;
    await this.queued();
  }

  private readonly queued = queuedRead(this._loading, () => this.read());

  private async read(): Promise<void> {
    this.last = Date.now();
    try {
      const result = await this.bridge.invoke<{ projects: ProjectItems[] }>("azure_work_items", {
        dirs: this.pulls.dirs(),
      });
      this._projects.set(result?.projects ?? []);
      this._failed.set(false);
    } catch (err) {
      console.error("azure_work_items failed", err);
      this._failed.set(true);
    }
  }

  /** Opens a work item in the browser; only Azure DevOps links. */
  async openUrl(url: string): Promise<void> {
    if (url.startsWith("https://dev.azure.com/")) await this.bridge.openUrl(url);
  }
}
