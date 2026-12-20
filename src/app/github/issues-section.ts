import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  HostListener,
  computed,
  inject,
  signal,
} from "@angular/core";
import { ageText } from "../deliver/deliver-status";
import { AgentRuns } from "./agent-runs";
import { AgentActions, issueTarget } from "./agent-actions";
import {
  GithubIssues,
  issueKey,
  type Issue,
  issueProgress,
  labelChips,
  type StateFilter,
} from "./issues";
import { IssueFormPane } from "./issue-form/issue-form";
import { checkBadges, checksText, errorText, isGithubUrl } from "./pulls";
import {
  HxButton,
  HxField,
  HxSelect,
  HxCheckbox,
  HxInput,
  HxMessage,
  HxProgressBar,
  HxTooltip,
} from "@gravionlabs/helix-ui";
import { LoadingRows } from "../ui/loading/loading-rows";
import { Icon } from "../ui/icon/icon";
import { selectOptions } from "../ui/select/select-options";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/** The "Issues" section of the GitHub tab: the issue tree per repository with linked pull requests. */
@Component({
  selector: "app-github-issues",
  templateUrl: "./issues-section.html",
  imports: [
    LoadingRows,
    HxButton,
    IssueFormPane,
    HxField,
    HxSelect,
    HxCheckbox,
    HxInput,
    HxMessage,
    HxProgressBar,
    HxTooltip,
    Icon,
    DialogShell,
  ],
  styleUrl: "./issues-section.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class IssuesSection {
  protected readonly issues = inject(GithubIssues);
  private readonly agentActions = inject(AgentActions);
  protected readonly runs = inject(AgentRuns);
  protected readonly stateOptions = [
    { label: "Open", value: "open" },
    { label: "Closed", value: "closed" },
  ];
  /** The leading labels of the shown repositories, in list order, once each (any case). */
  protected readonly levelOptions = computed(() => {
    const names = new Map<string, string>();
    for (const r of this.issues.result() ?? []) {
      for (const l of this.issues.leading.of(r.root)) {
        if (!names.has(l.name.toLowerCase())) names.set(l.name.toLowerCase(), l.name);
      }
    }
    return [{ label: "All levels", value: "" }, ...selectOptions([...names.values()])];
  });
  protected readonly labelOptions = computed(() => [
    { label: "All labels", value: "" },
    ...selectOptions(this.issues.labelNames()),
  ]);
  protected readonly assigneeOptions = computed(() => [
    { label: "Anyone", value: "" },
    ...selectOptions(this.issues.assigneeNames()),
  ]);
  protected readonly milestoneOptions = computed(() => selectOptions(this.issues.bulkMilestones()));
  protected readonly bulkLabelOptions = computed(() => selectOptions(this.issues.bulkLabels()));
  protected readonly closeOptions = [
    { label: "Close as completed", value: "completed" },
    { label: "Close as not planned", value: "not_planned" },
  ];
  /** The reason of a bulk close waiting for the confirmation; nothing is sent before it. */
  protected readonly pendingClose = signal<"completed" | "not_planned" | null>(null);
  protected readonly closeText = { completed: "completed", not_planned: "not planned" };
  protected readonly labelChips = labelChips;
  protected readonly progress = issueProgress;
  protected readonly checkBadges = checkBadges;
  protected readonly errorText = errorText;
  protected readonly checksText = checksText;
  protected readonly isGithubUrl = isGithubUrl;
  protected readonly ageText = ageText;
  /** The clock of the ages of the repository copies. */
  protected readonly now = signal(Date.now());

  /** The `⋯` button or the context menu of an issue row; on a marked row, for the whole selection. */
  protected openRowMenu(event: MouseEvent, repo: string, root: string, issue: Issue): void {
    event.preventDefault();
    const marked = this.issues.markedIssues();
    const targets =
      marked.length > 1 && marked.some((m) => m.repo === repo && m.issue.number === issue.number)
        ? marked.map((m) => issueTarget(m.repo, m.root, m.issue, this.issues.leading.of(m.root)))
        : [issueTarget(repo, root, issue, this.issues.leading.of(root))];
    this.agentActions.openMenu(targets, event.clientX, event.clientY);
  }

  /** The checkbox: Shift marks the range since the last click. */
  protected onCheck(event: MouseEvent, repo: string, number: number): void {
    this.issues.mark(issueKey(repo, number), event.shiftKey ? "range" : "toggle");
    void this.issues.loadBulkOptions();
  }

  protected async bulkMilestone(title: string | null): Promise<void> {
    if (title) await this.issues.bulkEdit({ milestone: title });
  }

  protected async bulkAddLabel(name: string | null): Promise<void> {
    if (name) await this.issues.bulkEdit({ addLabels: [name] });
  }

  protected async bulkRemoveLabel(name: string | null): Promise<void> {
    if (name) await this.issues.bulkEdit({ removeLabels: [name] });
  }

  /** A picked reason asks first; Confirm sends it, Cancel or Escape leaves the selection as it is. */
  protected bulkClose(reason: string | null): void {
    if (reason === "completed" || reason === "not_planned") this.pendingClose.set(reason);
  }

  protected async confirmBulkClose(): Promise<void> {
    const reason = this.pendingClose();
    this.pendingClose.set(null);
    if (reason) await this.issues.bulkClose(reason);
  }

  protected exactTime(iso: string): string {
    return new Date(iso).toLocaleString();
  }

  constructor() {
    const timer = setInterval(() => this.now.set(Date.now()), 60_000);
    inject(DestroyRef).onDestroy(() => clearInterval(timer));
    void this.issues.load(false);
  }

  @HostListener("window:focus")
  protected onFocus(): void {
    void this.issues.load(false);
  }

  /** Up and Down move the cursor row, Enter opens its detail pane. */
  protected onKey(event: KeyboardEvent): void {
    // Inside a filter or button the key keeps its own meaning.
    if (event.target instanceof HTMLElement && event.target.closest("input, button, select"))
      return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      this.issues.moveCursor(event.key === "ArrowDown" ? 1 : -1);
    } else if (event.key === " " && this.issues.cursor()) {
      event.preventDefault();
      this.issues.mark(this.issues.cursor()!, event.shiftKey ? "range" : "toggle");
      void this.issues.loadBulkOptions();
    } else if (event.key === "Enter" && this.issues.cursor()) {
      event.preventDefault();
      this.issues.openCursor();
    }
  }

  /** A click on a row (not on its buttons) puts the cursor there and opens the pane. */
  protected onClick(event: MouseEvent): void {
    if (!(event.target instanceof HTMLElement) || event.target.closest("input, button, select")) {
      return;
    }
    const row = event.target.closest<HTMLElement>("li.row[data-number]");
    if (!row) return;
    // Cmd/Ctrl-click and Shift-click select instead of opening the pane.
    if (event.metaKey || event.ctrlKey || event.shiftKey) {
      const repo = row.dataset["repo"] ?? "";
      this.onCheck(event, repo, Number(row.dataset["number"]));
      return;
    }
    void this.issues.openDetail(row.dataset["repo"] ?? "", Number(row.dataset["number"]));
  }

  protected value(event: Event): string {
    return (event.target as HTMLInputElement).value;
  }

  protected setLevel(value: string | null): void {
    this.issues.level.set(value || null);
  }

  protected setState(value: string | null): void {
    void this.issues.setState(value as StateFilter);
  }
}
