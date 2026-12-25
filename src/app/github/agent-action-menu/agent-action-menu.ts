import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  Injector,
  inject,
  signal,
} from "@angular/core";
import { GhAwCloud } from "../../core/gh-aw-cloud";
import { ScriptRuns } from "../../core/script-runs";
import { SettingsStore } from "../../core/settings";
import { SpacesStore } from "../../core/spaces-store";
import { TauriBridge } from "../../core/tauri";
import type { ScriptList, ScriptRow } from "../../core/scripts";
import { AgentActions, type ActionTarget } from "../agent-actions";
import { IssueTasks } from "../issue-task";
import { DeliverLauncher } from "../../deliver/deliver-launcher";
import { ContextMenu } from "../../ui/context-menu/context-menu";
import type { MenuGroup, MenuPick } from "../../ui/context-menu/menu-model";

const START_TASK = "start-task";
const DELIVER = "deliver";
/** Ids of the gh-aw entries: the prefix and the file name, so no action id can collide. */
const WORKFLOW = "gh-aw:";
const TRIAL = "gh-aw-trial:";

/** The gh-aw workflows of the repository of the menu's row, with the space they run in. */
interface Workflows {
  target: ActionTarget;
  spaceId: string;
  rows: readonly ScriptRow[];
}

/** Why `row` does not run on `target`; `null` when it can. */
function workflowRefusal(row: ScriptRow, target: ActionTarget): string | null {
  if (row.errors.length > 0) return "the workflow is invalid";
  return (target.kind === "pr" ? row.pullRefusal : row.issueRefusal) ?? null;
}

/**
 * The popup of the agent actions of a row (the `⋯` button or the context menu). Shift+click on an
 * entry opens the harness and model dialog. Escape or a click elsewhere closes it.
 */
@Component({
  selector: "app-agent-action-menu",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [ContextMenu],
  templateUrl: "./agent-action-menu.html",
})
export class AgentActionMenu {
  protected readonly actions = inject(AgentActions);
  protected readonly issueTasks = inject(IssueTasks);
  private readonly deliver = inject(DeliverLauncher);
  private readonly settings = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpacesStore);
  /** `ScriptRuns` is asked for on a pick: creating it opens the editor tabs and persists UI state. */
  private readonly injector = inject(Injector);
  private readonly workflows = signal<Workflows | null>(null);

  constructor() {
    effect((onCleanup) => {
      const targets = this.actions.menu()?.targets ?? [];
      this.workflows.set(null);
      // A workflow runs on one item of a GitHub repository, in its space on this machine.
      const [target] = targets;
      if (targets.length !== 1 || !target || target.azure) return;
      const space = this.spaces
        .snapshot()
        .spaces.find((s) => s.machine === undefined && s.cwd === target.root);
      if (!space) return;
      let stale = false;
      onCleanup(() => (stale = true));
      void this.bridge
        .invoke<ScriptList>("scripts_list", { dir: target.root })
        .then((list) => {
          if (stale) return;
          const rows = list.project.filter((r) => r.ghAw);
          this.workflows.set({ target, spaceId: space.space_id, rows });
        })
        // No entries then; the agent actions of the menu do not depend on them.
        .catch(() => undefined);
    });
  }
  /** The open issue or work item of the menu: it gets "Start task…" or "Open space" above the agent actions. */
  protected readonly openIssue = computed<ActionTarget | null>(() => {
    const t = this.actions.menu()?.targets ?? [];
    return t.length === 1 && t[0].kind === "issue" && t[0].state === "open" ? t[0] : null;
  });
  /**
   * The open issues of one repository the menu is for (marked rows, else the row): "Deliver…".
   * Not for a work item of Azure DevOps.
   */
  protected readonly deliverTarget = computed<ActionTarget[] | null>(() => {
    const targets = this.actions.menu()?.targets ?? [];
    const [first] = targets;
    if (!this.settings.deliverEnabled() || first?.azure) return null;
    if (!first || !targets.every((t) => t.kind === "issue" && t.state === "open")) return null;
    if (!targets.every((t) => t.root === first.root)) return null;
    return [...targets];
  });
  protected readonly offered = computed(() => {
    const m = this.actions.menu();
    return m ? this.actions.offered(m.targets) : [];
  });

  protected readonly groups = computed<MenuGroup[]>(() => {
    const issue = this.openIssue();
    return [
      {
        id: "actions",
        items: [
          ...(issue
            ? [
                {
                  id: START_TASK,
                  label: this.issueTasks.label(issue.root, issue.number),
                  testId: "menu-start-task",
                },
              ]
            : []),
          ...(this.deliverTarget()
            ? [{ id: DELIVER, label: "Deliver…", testId: "menu-deliver" }]
            : []),
          ...this.offered().map((o) => ({
            id: o.action.id,
            label: o.action.label,
            disabled: o.enabled ? false : (o.reason ?? true),
            testId: "menu-action",
          })),
        ],
      },
      ...this.workflowGroups(),
    ];
  });

  private workflowGroups(): MenuGroup[] {
    const w = this.workflows();
    if (!w || w.rows.length === 0) return [];
    return [
      {
        id: "workflows",
        label: "Agentic workflows",
        items: [
          ...w.rows.map((row) => ({
            id: `${WORKFLOW}${row.fileName}`,
            label: row.name,
            shortcut: row.trust ?? undefined,
            disabled: workflowRefusal(row, w.target) ?? false,
            testId: "menu-workflow",
          })),
          ...w.rows.map((row) => ({
            id: `${TRIAL}${row.fileName}`,
            label: `Try ${row.name} in a scratch repository…`,
            disabled: row.errors.length > 0 ? "the workflow is invalid" : false,
            testId: "menu-workflow-trial",
          })),
        ],
      },
    ];
  }

  private runWorkflow(id: string): void {
    const w = this.workflows();
    const row = w?.rows.find((r) => `${WORKFLOW}${r.fileName}` === id);
    this.actions.closeMenu();
    if (!w || !row || workflowRefusal(row, w.target)) return;
    const { kind, repo, number, root } = w.target;
    this.injector.get(ScriptRuns).start(row, "workflows", w.spaceId, root, { kind, repo, number });
  }

  private tryWorkflow(id: string): void {
    const w = this.workflows();
    const row = w?.rows.find((r) => `${TRIAL}${r.fileName}` === id);
    this.actions.closeMenu();
    if (!w || !row || row.errors.length > 0) return;
    const { root, url } = w.target;
    void this.injector.get(GhAwCloud).trial(row, w.spaceId, root, url);
  }

  protected choose(pick: MenuPick): void {
    const m = this.actions.menu();
    if (!m) return;
    if (pick.id.startsWith(TRIAL)) {
      this.tryWorkflow(pick.id);
      return;
    }
    if (pick.id.startsWith(WORKFLOW)) {
      this.runWorkflow(pick.id);
      return;
    }
    if (pick.id === START_TASK) {
      const issue = this.openIssue();
      this.actions.closeMenu();
      if (issue) void this.issueTasks.start(issue.root, issue.number);
      return;
    }
    if (pick.id === DELIVER) {
      const target = this.deliverTarget();
      this.actions.closeMenu();
      if (target) this.deliver.openIssues(target);
      return;
    }
    const o = this.offered().find((x) => x.action.id === pick.id);
    if (o) void this.actions.request(o.action, m.targets, pick.shiftKey);
  }

  protected close(): void {
    this.actions.closeMenu();
  }
}
