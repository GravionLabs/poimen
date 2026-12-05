import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxCheckbox, HxField, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import type { RepoCandidate } from "../core/repo-groups-model";
import { SettingsStore } from "../core/settings";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * "Create repository group…" of the explorer (#1436): the git repositories one level below a
 * folder, preselected, and a name. A repository without a GitHub `origin` cannot be named
 * `owner/repo`, so it is listed but not offered. Saving appends the group to `repoGroups`.
 */
@Component({
  selector: "app-repo-group-dialog",
  imports: [DialogShell, HxButton, HxCheckbox, HxField, HxInput, HxMessage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./repo-group-dialog.html",
  styles: `
    .candidates {
      margin: 0 0 var(--h-space-3);
      padding: 0;
      list-style: none;
    }
    .candidates li {
      display: flex;
      gap: var(--h-space-2);
      align-items: center;
      padding: calc(var(--h-space-1) * 0.5) 0;
    }
  `,
})
export class RepoGroupDialog {
  private readonly store = inject(SettingsStore);

  @Input({ required: true }) folder = "";
  @Input({ required: true }) candidates: RepoCandidate[] = [];
  @Output() readonly closed = new EventEmitter<void>();

  protected readonly name = signal<string | null>(null);
  protected readonly unchecked = signal<ReadonlySet<string>>(new Set());
  protected readonly failed = signal<string | null>(null);

  /** The name of the folder, until the user types one. */
  protected get nameValue(): string {
    return this.name() ?? this.folder.split(/[\\/]/).filter(Boolean).pop() ?? "";
  }

  protected get chosen(): string[] {
    return this.candidates.flatMap((c) =>
      c.repo !== null && !this.unchecked().has(c.repo) ? [c.repo] : [],
    );
  }

  protected get error(): string | null {
    const name = this.nameValue.trim();
    if (name === "") return "A name is required";
    if (this.store.settings().repoGroups.some((g) => g.name === name)) {
      return `Another group is "${name}"`;
    }
    return null;
  }

  protected setName(event: Event): void {
    this.name.set((event.target as HTMLInputElement).value);
  }

  protected toggle(repo: string, event: Event): void {
    const on = (event.target as HTMLInputElement).checked;
    this.unchecked.update((s) => {
      const next = new Set(s);
      if (on) next.delete(repo);
      else next.add(repo);
      return next;
    });
  }

  protected async save(): Promise<void> {
    if (this.error !== null) return;
    const groups = [
      ...this.store.settings().repoGroups,
      { name: this.nameValue.trim(), repos: this.chosen },
    ];
    if (await this.store.setRepoGroups(groups)) this.closed.emit();
    else this.failed.set(this.store.writeError());
  }
}
