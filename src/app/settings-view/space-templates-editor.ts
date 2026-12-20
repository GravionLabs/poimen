import {
  HxButton,
  HxInput,
  HxField,
  HxSelect,
  HxInputGroup,
  HxMessage,
} from "@gravionlabs/helix-ui";
import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { parseHarnesses, SettingsStore, type HarnessInfo } from "../core/settings";
import {
  addPane,
  parseSpaceLayout,
  removePane,
  updatePane,
  type SpaceLayout,
} from "../core/space-layout";
import {
  emptyTemplate,
  hasErrors,
  isDefaultTemplate,
  matchLabel,
  templateErrors,
  type RemoteMatch,
  type SpaceTemplate,
} from "../core/space-templates";
import { draftSlot, EditorDrafts, entryIndex, sameEntry, STALE_DRAFT } from "../core/editor-drafts";
import { TauriBridge } from "../core/tauri";
import { SettingsTransfer } from "../core/settings-transfer";
import { SettingsImportPanel } from "./settings-import-panel";
import { selectOptions, type SelectOption } from "../ui/select/select-options";

/** Where the layout of the draft started: none, a source, or edited by hand. */
type LayoutSource = "none" | "default" | "user" | "custom" | `preset:${string}` | `named:${string}`;

interface Editing {
  /** Index in `spaceTemplates`; `null` for a new template. */
  index: number | null;
  /** The template as it was when the edit started. */
  base: SpaceTemplate;
  draft: SpaceTemplate;
  /** Where the layout of the draft started. */
  source: LayoutSource;
  /** The default template: the form has no directory and no remote. */
  asDefault: boolean;
}

/** The draft store's name of this editor. */
const EDITOR = "space-templates-editor";

/** The list stays usable beside the form, so each template keeps its own draft. */
function entryKey(index: number | null, draft: SpaceTemplate, asDefault: boolean): string {
  if (index !== null) return `template:${draft.name}`;
  return asDefault ? "new-default" : "new";
}

/** `dir` with a leading `~` made absolute with `home`; other paths stay as they are. */
function expandHome(dir: string, home: string | null): string | null {
  if (dir === "~" || dir.startsWith("~/")) return home ? home + dir.slice(1) : null;
  return dir;
}

/** Pane names of a layout, in order, joined for display. */
function panesText(layout: SpaceLayout): string {
  return layout.panes.map((p) => p.name).join(" · ");
}

function value(event: Event): string {
  return (event.target as HTMLInputElement).value;
}

/**
 * Settings page "Spaces": lists the space templates of the user config and edits them one at a
 * time in a form. Every change writes only `spaceTemplates`.
 */
@Component({
  selector: "app-space-templates-editor",
  imports: [SettingsImportPanel, HxButton, HxInput, HxField, HxSelect, HxInputGroup, HxMessage],
  templateUrl: "./space-templates-editor.html",
  styleUrls: ["./editor-base.css", "./pane-grid.css", "./space-templates-editor.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SpaceTemplatesEditor {
  private readonly store = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  protected readonly transfer = inject(SettingsTransfer);

  protected readonly settings = this.store.settings;
  protected readonly writeError = this.store.writeError;
  protected readonly templates = computed(() => this.settings().spaceTemplates);
  /** What the backend said about `spaceTemplates` while loading the config. */
  protected readonly warnings = computed(() =>
    this.settings().warnings.filter((w) => w.startsWith("spaceTemplates")),
  );
  protected readonly harnesses = signal<HarnessInfo[]>([]);
  private readonly drafts = inject(EditorDrafts);
  /** The entry whose form is open. */
  private readonly opened = draftSlot<string>(`${EDITOR}-open`);
  protected readonly editing = draftSlot<Editing>(EDITOR, {
    entry: () => this.opened() ?? "",
    unchanged: (e) => sameEntry(e.draft, e.base),
  });
  protected readonly source = computed(() => this.editing()?.source ?? "none");
  protected readonly staleText = STALE_DRAFT;
  /** Where the edited template is now (`entryIndex`). */
  private readonly at = computed(() => {
    const e = this.editing();
    return e ? entryIndex(this.templates(), e) : null;
  });
  protected readonly stale = computed(() => this.at() === -1);
  private readonly builtIn = signal<SpaceLayout | null>(null);
  private readonly presets = signal<{ name: string; layout: SpaceLayout }[]>([]);

  /** The default template (no directory and no remote), when there is one. */
  protected readonly defaultTemplate = computed(
    () => this.templates().find(isDefaultTemplate) ?? null,
  );
  /** The templates other than the default, with their index in `spaceTemplates`. */
  protected readonly listed = computed(() =>
    this.templates().flatMap((t, i) => (isDefaultTemplate(t) ? [] : [{ t, i }])),
  );

  protected readonly errors = computed(() => {
    const e = this.editing();
    if (!e) return {};
    const others = this.templates()
      .filter((_, i) => i !== this.at())
      .map((t) => t.name);
    const defaultTaken = this.templates().some((t, i) => i !== this.at() && isDefaultTemplate(t));
    return templateErrors(
      e.draft,
      others,
      this.harnesses().map((h) => h.id),
      defaultTaken,
    );
  });
  protected readonly valid = computed(() => !this.stale() && !hasErrors(this.errors()));
  /** The names of `layouts[]` a template can use. */
  protected readonly layoutNames = computed(() => this.settings().layouts.map((l) => l.name));
  /** The layout name of the draft when `layouts[]` has no such layout. */
  protected readonly unknownLayout = computed(() => {
    const l = this.editing()?.draft.layout;
    return typeof l === "string" && !this.layoutNames().includes(l) ? l : null;
  });
  protected readonly presetNames = computed(() => this.presets().map((p) => p.name));
  protected readonly harness = computed(() =>
    this.harnesses().find((h) => h.id === this.editing()?.draft.agent),
  );
  protected readonly matchLabel = matchLabel;
  protected readonly providers = [
    { label: "Any", value: "" },
    { label: "GitHub", value: "github" },
    { label: "Azure DevOps", value: "azure-devops" },
  ];
  /** The harnesses, plus the draft's own agent (not choosable) when none of them has its id. */
  protected readonly agentOptions = computed((): SelectOption[] => {
    const options: SelectOption[] = this.harnesses().map((h) => ({
      label: `${h.id}${h.available ? "" : " (not found)"}`,
      value: h.id,
    }));
    const agent = this.editing()?.draft.agent ?? "";
    if (!this.harness()) options.push({ label: agent || "Choose…", value: agent, disabled: true });
    return options;
  });
  /** Models of the chosen harness, plus the draft's own when the harness does not list it. */
  protected readonly modelOptions = computed(() => {
    const model = this.editing()?.draft.model;
    const listed = this.harness()?.models ?? [];
    const models = model && !listed.includes(model) ? [...listed, model] : listed;
    return [{ label: "Default", value: "" }, ...selectOptions(models)];
  });
  protected readonly layoutOptions = computed((): SelectOption[] => {
    const missing = this.unknownLayout();
    return [
      { label: "None (spaces.layout or the built-in default)", value: "none" },
      { label: "Built-in default", value: "default" },
      ...(this.settings().spacesLayout ? [{ label: "New space layout", value: "user" }] : []),
      ...this.layoutNames().map((n) => ({ label: `Layout: ${n}`, value: `named:${n}` })),
      ...(missing ? [{ label: `Layout: ${missing} (missing)`, value: `named:${missing}` }] : []),
      ...this.presetNames().map((p) => ({ label: `Project preset: ${p}`, value: `preset:${p}` })),
      ...(this.source() === "custom" ? [{ label: "Custom", value: "custom", disabled: true }] : []),
    ];
  });

  /** The panes of an inline layout; a layout name has none to edit here. */
  protected inlineLayout(l: SpaceTemplate["layout"]): SpaceLayout | null {
    return typeof l === "string" ? null : l;
  }

  /**
   * The layout a template uses, in words: its own panes, else `spaces.layout`, else the built-in
   * default, each with its source in brackets.
   */
  protected layoutText(t: SpaceTemplate): string {
    if (typeof t.layout === "string") return `layout "${t.layout}"`;
    if (t.layout) return panesText(t.layout);
    const shared = this.settings().spacesLayout;
    if (shared) return `${panesText(shared)} (spaces.layout)`;
    const built = this.builtIn();
    return built ? `${panesText(built)} (built-in)` : "built-in";
  }

  constructor() {
    if (this.editing()) void this.loadPresets();
    void this.store.defaultSpacesLayout().then((l) => this.builtIn.set(l));
    // The harnesses come from config.json, so they are read again when the settings change.
    effect(() => {
      this.settings();
      void this.bridge
        .invoke<unknown>("get_harnesses")
        .then((raw) => this.harnesses.set(parseHarnesses(raw)))
        .catch(() => this.harnesses.set([]));
    });
  }

  /** Exports the template `name` (with its layout) to a file chosen in the save dialog. */
  protected exportTemplate(name: string): void {
    void this.transfer.export(name);
  }

  /** Picks a file and shows which templates it adds or changes; nothing is written yet. */
  protected importTemplate(): void {
    void this.transfer.choose("template");
  }

  protected add(): void {
    const first = this.harnesses().find((h) => h.available) ?? this.harnesses()[0];
    this.open(null, emptyTemplate(first?.id ?? ""), false);
  }

  protected edit(index: number): void {
    const draft = structuredClone(this.templates()[index]);
    this.open(index, draft, isDefaultTemplate(draft));
  }

  /** Edits the default template in the form without a directory and a remote. */
  protected editDefault(): void {
    const index = this.templates().findIndex(isDefaultTemplate);
    if (index >= 0) this.edit(index);
  }

  /** Adds the default template: no match, named `default`. */
  protected addDefault(): void {
    const first = this.harnesses().find((h) => h.available) ?? this.harnesses()[0];
    this.open(null, { ...emptyTemplate(first?.id ?? ""), name: "default" }, true);
  }

  protected removeDefault(): void {
    const index = this.templates().findIndex(isDefaultTemplate);
    if (index >= 0) void this.remove(index);
  }

  private open(index: number | null, draft: SpaceTemplate, asDefault = false): void {
    const key = entryKey(index, draft, asDefault);
    this.presets.set([]);
    this.opened.set(key);
    const kept = this.drafts.get<Editing>(EDITOR, key);
    if (!kept || sameEntry(kept.draft, kept.base)) {
      const source: LayoutSource =
        typeof draft.layout === "string"
          ? `named:${draft.layout}`
          : draft.layout
            ? "custom"
            : "none";
      this.editing.set({ index, base: draft, draft, asDefault, source });
    }
    void this.loadPresets();
  }

  protected cancel(): void {
    this.editing.set(null);
    this.opened.set(null);
  }

  protected async save(): Promise<void> {
    const e = this.editing();
    if (!e || !this.valid()) return;
    const list = [...this.templates()];
    const at = this.at();
    if (at === null) list.push(e.draft);
    else list[at] = e.draft;
    if (await this.store.setSpaceTemplates(list)) this.cancel();
  }

  protected async remove(index: number): Promise<void> {
    const removed = this.templates()[index];
    const open = this.at() === index;
    if (!(await this.store.setSpaceTemplates(this.templates().filter((_, i) => i !== index)))) {
      return;
    }
    // Removing a template discards its draft; the drafts of the others stay.
    if (open) this.cancel();
    else this.drafts.set(EDITOR, entryKey(index, removed, false), null);
  }

  private patch(change: Partial<SpaceTemplate>): void {
    this.editing.update((e) => (e ? { ...e, draft: { ...e.draft, ...change } } : e));
  }

  private setLayoutSource(source: LayoutSource): void {
    this.editing.update((e) => (e ? { ...e, source } : e));
  }

  protected setName(event: Event): void {
    this.patch({ name: value(event) });
  }

  protected setDir(event: Event): void {
    this.patch({ dir: value(event) });
    void this.loadPresets();
  }

  protected async browse(): Promise<void> {
    const dir = await this.bridge.pickDirectory();
    if (dir) {
      this.patch({ dir });
      void this.loadPresets();
    }
  }

  protected setProvider(provider: string | null): void {
    this.patch({
      remote:
        provider === "github"
          ? { provider, owner: "" }
          : provider === "azure-devops"
            ? { provider, organization: "", project: "" }
            : null,
    });
  }

  protected setRemoteField(field: "owner" | "organization" | "project", event: Event): void {
    const remote = this.editing()?.draft.remote;
    if (remote) this.patch({ remote: { ...remote, [field]: value(event) } as RemoteMatch });
  }

  protected setAgent(agent: string | null): void {
    this.patch({ agent: agent ?? "", model: null });
  }

  protected setModel(model: string | null): void {
    this.patch({ model: model || null });
  }

  protected setSource(picked: string | null): void {
    const source = (picked ?? "none") as LayoutSource;
    if (source.startsWith("named:")) {
      this.setLayoutSource(source);
      this.patch({ layout: source.slice(6) });
      return;
    }
    const layout =
      source === "none"
        ? null
        : source === "default"
          ? this.builtIn()
          : source === "user"
            ? this.settings().spacesLayout
            : source.startsWith("preset:")
              ? (this.presets().find((p) => p.name === source.slice(7))?.layout ?? null)
              : null;
    if (source === "custom") return;
    this.setLayoutSource(layout ? source : "none");
    this.patch({ layout: layout ? structuredClone(layout) : null });
  }

  protected setPaneName(index: number, event: Event): void {
    this.changePanes((p) => updatePane(p, index, { name: value(event) }));
  }

  protected setPaneCommand(index: number, event: Event): void {
    const command = value(event);
    this.changePanes((p) => updatePane(p, index, { command: command === "" ? null : command }));
  }

  protected addPane(): void {
    this.changePanes(addPane);
  }

  protected removePane(index: number): void {
    this.changePanes((p) => removePane(p, index));
  }

  private changePanes(change: (panes: SpaceLayout["panes"]) => SpaceLayout["panes"]): void {
    const layout = this.editing()?.draft.layout;
    if (!layout || typeof layout === "string") return;
    this.setLayoutSource("custom");
    this.patch({ layout: { panes: change(layout.panes) } });
  }

  /** The project presets of the repository of the draft's directory, when it is known. */
  private async loadPresets(): Promise<void> {
    const dir = this.editing()?.draft.dir?.trim();
    const expanded = dir ? expandHome(dir, untracked(this.settings).home) : null;
    if (!expanded) {
      this.presets.set([]);
      return;
    }
    try {
      const raw = await this.bridge.invoke<{ config?: { presets?: unknown } }>("project_config", {
        dir: expanded,
      });
      if (this.editing()?.draft.dir?.trim() !== dir) return;
      const list = Array.isArray(raw?.config?.presets) ? raw.config.presets : [];
      this.presets.set(
        list.flatMap((p: unknown) => {
          const r = p as Record<string, unknown>;
          const layout = parseSpaceLayout(r?.["layout"]);
          return typeof r?.["name"] === "string" && layout ? [{ name: r["name"], layout }] : [];
        }),
      );
    } catch {
      this.presets.set([]);
    }
  }
}
