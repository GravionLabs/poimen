import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxSelect } from "@gravionlabs/helix-ui";
import { isSlug } from "../core/repo-groups-model";
import { SettingsStore } from "../core/settings";
import { TaskStarter } from "../core/task-start";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { selectOptions } from "../ui/select/select-options";

/**
 * "Start multi-repo task…" (#1595, ADR 0029): the repositories (a group's or typed by hand), the
 * branch name, a base per repository (blank: its default branch) and an optional issue number.
 * `TaskStarter.startMulti` creates the worktrees and opens the space; a failure stays in the
 * dialog and names the repository.
 */
@Component({
  selector: "app-multi-task-dialog",
  imports: [DialogShell, HxButton, HxField, HxInput, HxMessage, HxSelect],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./multi-task-dialog.html",
  styles: `
    .repos {
      margin: 0 0 var(--h-space-3);
      padding: 0;
      list-style: none;
    }
    .repos li {
      display: flex;
      gap: var(--h-space-2);
      align-items: center;
      padding: calc(var(--h-space-1) * 0.5) 0;
    }
    .repo-name {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    .add-repo {
      display: flex;
      gap: var(--h-space-2);
      align-items: flex-end;
    }
    .grow {
      flex: 1;
    }
  `,
})
export class MultiTaskDialog {
  private readonly tasks = inject(TaskStarter);
  private readonly settings = inject(SettingsStore);

  /** The repositories listed when the dialog opens. */
  @Input() initial: readonly string[] = [];
  @Output() readonly closed = new EventEmitter<void>();

  /** The user's changes to the list; null until the first one. */
  private readonly edited = signal<string[] | null>(null);
  protected get repos(): readonly string[] {
    return this.edited() ?? this.initial;
  }
  protected readonly bases = signal<Record<string, string>>({});
  protected readonly branch = signal("");
  protected readonly issue = signal("");
  protected readonly entry = signal("");
  protected readonly failed = signal<string | null>(null);
  protected readonly busy = signal(false);

  protected readonly groupOptions = computed(() => [
    { label: "Add a group…", value: "" },
    ...selectOptions(this.settings.settings().repoGroups.map((g) => g.name)),
  ]);

  protected get entryError(): string | null {
    const entry = this.entry().trim();
    if (entry === "") return null;
    if (!isSlug(entry)) return "Use owner/repo";
    return this.repos.includes(entry) ? "Already listed" : null;
  }
  protected get issueError(): string | null {
    const issue = this.issue().trim();
    return issue === "" || /^#?[1-9]\d*$/.test(issue) ? null : "Use an issue number";
  }
  protected get branchError(): string | null {
    const branch = this.branch().trim();
    if (branch === "") return "A branch name is required";
    return /\s|\.\.|[~^:?*[\\]/.test(branch) ? "Not a valid branch name" : null;
  }
  protected get valid(): boolean {
    return (
      this.repos.length >= 2 &&
      this.branchError === null &&
      this.issueError === null &&
      !this.busy()
    );
  }

  protected value(event: Event): string {
    return (event.target as HTMLInputElement).value;
  }

  protected addGroup(name: string | null): void {
    const group = this.settings.settings().repoGroups.find((g) => g.name === name);
    if (!group) return;
    const list = this.repos;
    this.edited.set([...list, ...group.repos.filter((r) => isSlug(r) && !list.includes(r))]);
  }

  protected addEntry(): void {
    const entry = this.entry().trim();
    if (entry === "" || this.entryError !== null) return;
    this.edited.set([...this.repos, entry]);
    this.entry.set("");
  }

  protected remove(repo: string): void {
    this.edited.set(this.repos.filter((r) => r !== repo));
  }

  protected setBase(repo: string, base: string): void {
    this.bases.update((b) => ({ ...b, [repo]: base }));
  }

  protected async start(): Promise<void> {
    if (!this.valid) return;
    this.busy.set(true);
    this.failed.set(null);
    const issue = this.issue().trim().replace(/^#/, "");
    try {
      const error = await this.tasks.startMulti({
        branch: this.branch(),
        repos: this.repos.map((repo) => ({ repo, base: this.bases()[repo] ?? "" })),
        issue: issue === "" ? null : Number(issue),
      });
      if (error === null) this.closed.emit();
      else this.failed.set(error);
    } finally {
      this.busy.set(false);
    }
  }
}
