import { HxButton, HxField, HxInput, HxMessage } from "@gravionlabs/helix-ui";
import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { SettingsStore } from "../core/settings";
import { TaskStarter } from "../core/task-start";
import { draftSlot, entryIndex, sameEntry, STALE_DRAFT } from "../core/editor-drafts";
import { TauriBridge } from "../core/tauri";
import { isSlug, stateLabel, type EntryState, type RepoGroup } from "../core/repo-groups-model";

interface Editing {
  /** Index in `repoGroups`; `null` for a new group. */
  index: number | null;
  /** The group as it was when the edit started. */
  base: RepoGroup;
  draft: RepoGroup;
  /** The text of the "add a repository" field. */
  entry: string;
}

/**
 * Settings page "Repository groups": the named lists of `owner/repo` of `repoGroups[]` (#1436,
 * ADR 0029), listed and edited one at a time. Every change writes only `repoGroups`. An entry
 * that is not a clone here ("not cloned") or not `owner/repo` is shown and stays in the file.
 */
@Component({
  selector: "app-repo-groups-editor",
  imports: [HxButton, HxField, HxInput, HxMessage],
  templateUrl: "./repo-groups-editor.html",
  styleUrls: ["./editor-base.css", "./repo-groups-editor.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class RepoGroupsEditor {
  private readonly store = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  private readonly tasks = inject(TaskStarter);

  protected readonly groups = computed(() => this.store.settings().repoGroups);
  protected readonly warnings = computed(() =>
    this.store.settings().warnings.filter((w) => w.startsWith("repoGroups")),
  );
  protected readonly writeError = this.store.writeError;
  protected readonly editing = draftSlot<Editing>("repo-groups-editor", {
    unchanged: (e) => e.entry === "" && sameEntry(e.draft, e.base),
  });
  protected readonly staleText = STALE_DRAFT;
  /** Where the edited group is now (`entryIndex`). */
  private readonly at = computed(() => {
    const e = this.editing();
    return e ? entryIndex(this.groups(), e) : null;
  });
  protected readonly stale = computed(() => this.at() === -1);
  /** The state of each entry on this machine; an entry not answered yet shows none. */
  protected readonly states = signal<Record<string, EntryState>>({});

  /** Why the draft cannot be saved, per field; `null` when it can. */
  protected readonly errors = computed(() => {
    const e = this.editing();
    if (!e) return null;
    const name = e.draft.name.trim();
    const taken = this.groups().some((g, i) => i !== this.at() && g.name === name);
    const entry = e.entry.trim();
    return {
      name: name === "" ? "A name is required" : taken ? `Another group is "${name}"` : null,
      entry:
        entry === ""
          ? null
          : !isSlug(entry)
            ? "Use owner/repo"
            : e.draft.repos.includes(entry)
              ? "Already in the group"
              : null,
    };
  });
  protected readonly valid = computed(() => {
    const errors = this.errors();
    return !this.stale() && errors !== null && errors.name === null;
  });
  protected readonly canAdd = computed(() => {
    const e = this.editing();
    return !!e && e.entry.trim() !== "" && this.errors()?.entry === null;
  });

  constructor() {
    effect(() => {
      const repos = [
        ...new Set([
          ...this.groups().flatMap((g) => g.repos),
          ...(this.editing()?.draft.repos ?? []),
        ]),
      ];
      untracked(() => void this.refreshStates(repos));
    });
  }

  protected label(repo: string): string {
    return stateLabel(this.states()[repo]);
  }

  protected add(): void {
    const base: RepoGroup = { name: "", repos: [] };
    this.editing.set({ index: null, base, draft: base, entry: "" });
  }

  protected edit(index: number): void {
    const g = this.groups()[index];
    this.editing.set({ index, base: g, draft: { name: g.name, repos: [...g.repos] }, entry: "" });
  }

  /** Opens "Start multi-repo task…" with the repositories of group `index`. */
  protected startTask(index: number): void {
    this.tasks.openMulti(this.groups()[index].repos);
  }

  protected cancel(): void {
    this.editing.set(null);
  }

  protected setName(event: Event): void {
    this.patch({ draft: { ...this.draft(), name: (event.target as HTMLInputElement).value } });
  }

  protected setEntry(event: Event): void {
    this.patch({ entry: (event.target as HTMLInputElement).value });
  }

  protected addEntry(): void {
    const e = this.editing();
    if (!e || !this.canAdd()) return;
    this.patch({
      draft: { ...e.draft, repos: [...e.draft.repos, e.entry.trim()] },
      entry: "",
    });
  }

  protected removeEntry(repo: string): void {
    const d = this.draft();
    this.patch({ draft: { ...d, repos: d.repos.filter((r) => r !== repo) } });
  }

  protected async save(): Promise<void> {
    const e = this.editing();
    if (!e || !this.valid()) return;
    const list = [...this.groups()];
    const draft: RepoGroup = { name: e.draft.name.trim(), repos: e.draft.repos };
    const at = this.at();
    if (at === null) list.push(draft);
    else list[at] = draft;
    if (await this.store.setRepoGroups(list)) this.editing.set(null);
  }

  protected async remove(index: number): Promise<void> {
    await this.store.setRepoGroups(this.groups().filter((_, i) => i !== index));
  }

  private draft(): RepoGroup {
    return this.editing()?.draft ?? { name: "", repos: [] };
  }

  private patch(change: Partial<Editing>): void {
    const e = this.editing();
    if (e) this.editing.set({ ...e, ...change });
  }

  private async refreshStates(repos: string[]): Promise<void> {
    if (repos.length === 0) return this.states.set({});
    try {
      this.states.set(
        await this.bridge.invoke<Record<string, EntryState>>("repo_group_states", { repos }),
      );
    } catch {
      // the states are a hint: without them the entries show as they are
    }
  }
}
