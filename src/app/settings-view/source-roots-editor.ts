import { HxButton, HxField, HxInput, HxMessage, HxSelect } from "@gravionlabs/helix-ui";
import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { SettingsStore } from "../core/settings";
import { draftSlot, entryIndex, sameEntry, STALE_DRAFT } from "../core/editor-drafts";
import {
  SOURCE_PROVIDERS,
  URL_HINT,
  pathError,
  urlError,
  type SourceProvider,
  type SourceRoot,
} from "../core/source-roots-model";

interface Editing {
  /** Index in `sourceRoots`; `null` for a new root. */
  index: number | null;
  /** The entry as it was when the edit started. */
  base: SourceRoot;
  draft: SourceRoot;
}

/**
 * Settings page "Source roots": the directories of `sourceRoots[]` (#1715, ADR 0030), each the
 * home of the repositories of one GitHub owner or Azure DevOps project, edited one at a time.
 * Every change writes only `sourceRoots`; roots are per machine and never exported.
 */
@Component({
  selector: "app-source-roots-editor",
  imports: [HxButton, HxField, HxInput, HxMessage, HxSelect],
  templateUrl: "./source-roots-editor.html",
  styleUrls: ["./editor-base.css", "./source-roots-editor.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SourceRootsEditor {
  private readonly store = inject(SettingsStore);

  protected readonly providers = SOURCE_PROVIDERS;
  protected readonly roots = computed(() => this.store.settings().sourceRoots);
  protected readonly warnings = computed(() =>
    this.store.settings().warnings.filter((w) => w.startsWith("sourceRoots")),
  );
  protected readonly writeError = this.store.writeError;
  protected readonly editing = draftSlot<Editing>("source-roots-editor", {
    unchanged: (e) => sameEntry(e.draft, e.base),
  });
  protected readonly staleText = STALE_DRAFT;
  /** Where the edited entry is now (`entryIndex`). */
  private readonly at = computed(() => {
    const e = this.editing();
    return e ? entryIndex(this.roots(), e) : null;
  });
  protected readonly stale = computed(() => this.at() === -1);

  protected hint(provider: SourceProvider): string {
    return URL_HINT[provider];
  }

  protected providerLabel(provider: SourceProvider): string {
    return SOURCE_PROVIDERS.find((p) => p.value === provider)?.label ?? provider;
  }

  /** Why the draft cannot be saved, per field. */
  protected readonly errors = computed(() => {
    const e = this.editing();
    if (!e) return null;
    const path = e.draft.path.trim();
    const taken = this.roots().some((r, i) => i !== this.at() && r.path.trim() === path);
    return {
      path: pathError(path) ?? (taken ? "Another root has this path" : null),
      url: urlError(e.draft.provider, e.draft.url),
    };
  });
  protected readonly valid = computed(() => {
    const errors = this.errors();
    return !this.stale() && errors !== null && errors.path === null && errors.url === null;
  });

  protected add(): void {
    const base: SourceRoot = { path: "", provider: "github", url: "" };
    this.editing.set({ index: null, base, draft: { ...base } });
  }

  protected edit(index: number): void {
    const base = this.roots()[index];
    this.editing.set({ index, base, draft: { ...base } });
  }

  protected cancel(): void {
    this.editing.set(null);
  }

  protected setPath(event: Event): void {
    this.patch({ path: (event.target as HTMLInputElement).value });
  }

  protected setUrl(event: Event): void {
    this.patch({ url: (event.target as HTMLInputElement).value });
  }

  protected setProvider(provider: SourceProvider | null): void {
    if (provider) this.patch({ provider });
  }

  protected async save(): Promise<void> {
    const e = this.editing();
    if (!e || !this.valid()) return;
    const list = [...this.roots()];
    const draft: SourceRoot = {
      path: e.draft.path.trim(),
      provider: e.draft.provider,
      url: e.draft.url.trim(),
    };
    const at = this.at();
    if (at === null) list.push(draft);
    else list[at] = draft;
    if (await this.store.setSourceRoots(list)) this.editing.set(null);
  }

  protected async remove(index: number): Promise<void> {
    await this.store.setSourceRoots(this.roots().filter((_, i) => i !== index));
  }

  private patch(change: Partial<SourceRoot>): void {
    const e = this.editing();
    if (e) this.editing.set({ ...e, draft: { ...e.draft, ...change } });
  }
}
