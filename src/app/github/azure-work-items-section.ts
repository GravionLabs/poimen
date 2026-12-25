import { ChangeDetectionStrategy, Component, HostListener, inject } from "@angular/core";
import {
  HxButton,
  HxCheckbox,
  HxMessage,
  HxTooltip,
  HxTree,
  HxTreeNodeTemplate,
  type HxTreeSelection,
} from "@gravionlabs/helix-ui";
import { LoadingRows } from "../ui/loading/loading-rows";
import { AgentActions } from "./agent-actions";
import { AgentRuns } from "./agent-runs";
import { workItemTarget } from "./azure-targets";
import {
  AzureWorkItems,
  type WorkItem,
  type WorkItemGroup,
  type WorkItemNode,
} from "./azure-work-items";

/** The Azure DevOps work items below the issues (#1848). */
@Component({
  selector: "app-azure-work-items",
  imports: [HxButton, HxCheckbox, HxMessage, HxTooltip, HxTree, HxTreeNodeTemplate, LoadingRows],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./azure-work-items-section.html",
  styleUrl: "./azure-work-items-section.css",
})
export class AzureWorkItemsSection {
  protected readonly work = inject(AzureWorkItems);
  protected readonly runs = inject(AgentRuns);
  private readonly agentActions = inject(AgentActions);

  constructor() {
    void this.work.load(false);
  }

  @HostListener("window:focus")
  protected onFocus(): void {
    void this.work.load(false);
  }

  /**
   * A chosen node opens; the tree keeps no selection, so the same item opens again.
   * `hx-tree` has no activation output of its own.
   */
  protected open(tree: HxTree, nodes: WorkItemNode[], key: HxTreeSelection): void {
    if (typeof key !== "string") return;
    tree.selection.set(null);
    const find = (list: WorkItemNode[]): WorkItemNode | undefined =>
      list.reduce<WorkItemNode | undefined>(
        (found, node) => found ?? (node.key === key ? node : find(node.children ?? [])),
        undefined,
      );
    const url = find(nodes)?.data?.url;
    if (url) void this.work.openUrl(url);
  }

  /** The `⋯` button or the context menu of a row; nothing without a repository to run in. */
  protected openMenu(event: MouseEvent, group: WorkItemGroup, item: WorkItem): void {
    event.preventDefault();
    if (group.root === null) return;
    const target = workItemTarget(item, group.project, group.root, group.parents.has(item.id));
    this.agentActions.openMenu([target], event.clientX, event.clientY);
  }

  protected setMine(event: Event): void {
    this.work.mine.set((event.target as HTMLInputElement).checked);
  }
}
