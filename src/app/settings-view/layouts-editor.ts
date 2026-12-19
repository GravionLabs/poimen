import { HxButton, HxInput, HxField, HxMessage } from "@gravionlabs/helix-ui";
import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { SettingsStore } from "../core/settings";
import {
  duplicateLayout,
  emptyLayout,
  flatTabs,
  DEFAULT_LAYOUT,
  hasLayoutErrors,
  layoutFromPanes,
  layoutErrors,
  uniqueName,
  usedMessage,
  type LayoutTab,
  type NamedLayout,
} from "../core/named-layouts-edit";
import type { PaneSpec } from "../core/space-layout";
import { LayoutTabsEditor } from "./layout-tabs-editor";
import { draftSlot, entryIndex, sameEntry, STALE_DRAFT } from "../core/editor-drafts";

interface Editing {
  /** Index in `layouts`; `null` for a new layout. */
  index: number | null;
  /** The layout as it was when the edit started. */
  base: NamedLayout;
  draft: NamedLayout;
}

interface Renaming {
  index: number;
  base: NamedLayout;
  name: string;
}

function value(event: Event): string {
  return (event.target as HTMLInputElement | HTMLSelectElement).value;
}

/**
 * Settings page "Layouts": the named layouts of `layouts[]` (ADR 0011), listed and edited one at a
 * time: tabs with nested child tabs, per tab one terminal or a split tree, and where the tab goes
 * in the editor groups of the app. Every change writes only `layouts`.
 */
@Component({
  selector: "app-layouts-editor",
  imports: [LayoutTabsEditor, HxButton, HxInput, HxField, HxMessage],
  templateUrl: "./layouts-editor.html",
  styleUrls: ["./editor-base.css", "./layouts-editor.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class LayoutsEditor {
  private readonly store = inject(SettingsStore);

  protected readonly writeError = this.store.writeError;
  private readonly fallback = signal<PaneSpec[]>([]);
  /** `layouts[]` as written; the page's `layouts` adds `spaces.layout` as `default`. */
  private readonly stored = computed(() => this.store.settings().layouts);
  /**
   * The layouts the page lists. When `layouts[]` has no `default`, `spaces.layout` (else the
   * built-in default) shows as that layout; it is written to `layouts[]` on its first save.
   */
  protected readonly layouts = computed<NamedLayout[]>(() => {
    const list = this.stored();
    if (list.some((l) => l.name === DEFAULT_LAYOUT)) return list;
    const panes = this.store.settings().spacesLayout?.panes ?? this.fallback();
    return panes.length > 0 ? [layoutFromPanes(panes), ...list] : list;
  });
  /** Whether the entry `default` comes from `spaces.layout` and is not in `layouts[]` yet. */
  protected readonly defaultIsVirtual = computed(
    () => this.layouts().length > this.stored().length,
  );
  protected readonly templates = computed(() => this.store.settings().spaceTemplates);
  protected readonly warnings = computed(() =>
    this.store.settings().warnings.filter((w) => w.startsWith("layouts")),
  );
  protected readonly editing = draftSlot<Editing>("layouts-editor", {
    unchanged: (e) => sameEntry(e.draft, e.base),
  });
  protected readonly renaming = draftSlot<Renaming>("layouts-editor-rename", {
    unchanged: (r) => r.name === r.base.name,
  });
  protected readonly staleText = STALE_DRAFT;
  /** Where the edited layout is now (`entryIndex`). */
  private readonly at = computed(() => {
    const e = this.editing();
    return e ? entryIndex(this.layouts(), e) : null;
  });
  protected readonly stale = computed(() => this.at() === -1);
  /** Where the renamed layout is now. */
  protected readonly renameAt = computed(() => {
    const r = this.renaming();
    return r ? entryIndex(this.layouts(), r) : null;
  });
  /** The layout new spaces get without a template layout. */
  protected readonly defaultName = DEFAULT_LAYOUT;
  /** Why the last delete or rename was refused. */
  protected readonly refusal = signal<string | null>(null);

  protected readonly errors = computed(() => {
    const e = this.editing();
    if (!e) return null;
    const others = this.layouts()
      .filter((_, i) => i !== this.at())
      .map((l) => l.name);
    return layoutErrors(e.draft, others);
  });
  protected readonly valid = computed(() => {
    const e = this.errors();
    return !this.stale() && e !== null && !hasLayoutErrors(e);
  });

  constructor() {
    void this.store.defaultSpacesLayout().then((l) => this.fallback.set(l?.panes ?? []));
  }

  /** The tabs of the layout in words for the list: `agent · tests`. */
  protected summary(l: NamedLayout): string {
    return flatTabs(l.tabs)
      .map((t) => t.tab.name)
      .join(" · ");
  }

  /** The templates that use the layout, for the list. */
  protected usedBy(name: string): string[] {
    return this.templates()
      .filter((t) => t.layout === name)
      .map((t) => t.name);
  }

  protected add(): void {
    this.refusal.set(null);
    const name = uniqueName(
      "layout",
      this.layouts().map((l) => l.name),
    );
    const base = emptyLayout(name);
    this.editing.set({ index: null, base, draft: base });
  }

  protected edit(index: number): void {
    this.refusal.set(null);
    const base = this.layouts()[index];
    this.editing.set({ index, base, draft: structuredClone(base) });
  }

  protected cancel(): void {
    this.editing.set(null);
  }

  protected async save(): Promise<void> {
    const e = this.editing();
    if (!e || !this.valid()) return;
    const list = [...this.layouts()];
    const draft: NamedLayout = { ...e.draft, name: e.draft.name.trim() };
    const at = this.at();
    if (at === null) list.push(draft);
    else {
      const old = list[at].name;
      const refused = old === draft.name ? null : usedMessage(old, this.templates(), "rename");
      if (refused) {
        this.refusal.set(refused);
        return;
      }
      list[at] = draft;
    }
    this.refusal.set(null);
    if (await this.persist(list)) this.editing.set(null);
  }

  protected async duplicate(index: number): Promise<void> {
    this.refusal.set(null);
    const source = this.layouts()[index];
    const name = uniqueName(
      `${source.name} copy`,
      this.layouts().map((l) => l.name),
    );
    await this.persist([...this.layouts(), duplicateLayout(source, name)]);
  }

  /** Deletes the layout unless a template refers to it; the refusal names the templates. */
  protected async remove(index: number): Promise<void> {
    const name = this.layouts()[index].name;
    if (this.isVirtual(index)) {
      this.refusal.set(`"${name}" is the layout of spaces.layout; edit it to change it.`);
      return;
    }
    const refused = usedMessage(name, this.templates(), "delete");
    this.refusal.set(refused);
    if (refused) return;
    await this.persist(this.layouts().filter((_, i) => i !== index));
  }

  /** The entry `default` that comes from `spaces.layout` and is not stored yet. */
  protected isVirtual(index: number): boolean {
    return this.defaultIsVirtual() && this.layouts()[index]?.name === DEFAULT_LAYOUT;
  }

  protected startRename(index: number): void {
    if (this.isVirtual(index)) {
      this.refusal.set(`"${DEFAULT_LAYOUT}" is the layout of spaces.layout; it keeps its name.`);
      return;
    }
    this.refusal.set(null);
    const base = this.layouts()[index];
    this.renaming.set({ index, base, name: base.name });
  }

  protected renameInput(event: Event): void {
    const r = this.renaming();
    if (r) this.renaming.set({ ...r, name: value(event) });
  }

  protected cancelRename(): void {
    this.renaming.set(null);
  }

  protected renameError(): string | null {
    const r = this.renaming();
    if (!r) return null;
    const name = r.name.trim();
    if (this.renameAt() === -1) return STALE_DRAFT;
    if (!name) return "A name is required";
    const taken = this.layouts().some((l, i) => i !== this.renameAt() && l.name === name);
    return taken ? `Another layout is called "${name}"` : null;
  }

  protected async confirmRename(): Promise<void> {
    const r = this.renaming();
    if (!r || this.renameError()) return;
    const at = this.renameAt()!;
    const old = this.layouts()[at].name;
    const name = r.name.trim();
    if (name === old) {
      this.renaming.set(null);
      return;
    }
    const refused = usedMessage(old, this.templates(), "rename");
    this.refusal.set(refused);
    if (refused) return;
    const list = this.layouts().map((l, i) => (i === at ? { ...l, name } : l));
    if (await this.persist(list)) this.renaming.set(null);
  }

  /**
   * Writes `layouts[]`. The virtual `default` is kept out unless it was edited or renamed
   * away: until then `spaces.layout` stays the source (read only, ADR 0011).
   */
  private persist(list: NamedLayout[]): Promise<boolean> {
    const virtual = this.defaultIsVirtual() ? this.layouts()[0] : null;
    const out = virtual ? list.filter((l) => l !== virtual && !sameEntry(l, virtual)) : list;
    return this.store.setLayouts(out);
  }

  private change(edit: (d: NamedLayout) => NamedLayout): void {
    const e = this.editing();
    if (e) this.editing.set({ ...e, draft: edit(e.draft) });
  }

  protected setName(event: Event): void {
    this.change((d) => ({ ...d, name: value(event) }));
  }

  protected setTabs(tabs: LayoutTab[]): void {
    this.change((d) => ({ ...d, tabs }));
  }
}
