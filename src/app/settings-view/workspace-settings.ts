import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  inject,
  type TemplateRef,
  ViewChild,
} from "@angular/core";
import {
  type HxCustomSettingItem,
  type HxSettingsGroup,
  type HxSettingsPage,
  HxSettingsRegistry,
  type HxSettingsSection,
} from "@gravionlabs/helix-desktop";
import { HxButton, HxMessage, HxTooltip } from "@gravionlabs/helix-ui";
import { PALETTE_SOURCES } from "../core/palette-settings";
import { PaletteVisibility } from "../core/palette-visibility";
import { Schedules } from "../core/schedules";
import { SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { LayoutsEditor } from "./layouts-editor";
import { PaletteEditor } from "./palette-editor";
import { SchedulesEditor } from "./schedules-editor";
import { ShortcutsEditor } from "./shortcuts-editor";
import { BoardLanesEditor } from "./board-lanes-editor";
import { RepoGroupsEditor } from "./repo-groups-editor";
import { SourceRootsEditor } from "./source-roots-editor";
import { SnippetsEditor } from "./snippets-editor";
import { SpaceTemplatesEditor } from "./space-templates-editor";

/** `list` with the item at `index` moved by `delta` places (clamped); a copy. */
export function moved<T>(list: readonly T[], index: number, delta: number): T[] {
  const next = [...list];
  const target = Math.min(Math.max(index + delta, 0), next.length - 1);
  const [item] = next.splice(index, 1);
  next.splice(target, 0, item);
  return next;
}

const WINDOWS_ABSOLUTE = /^[A-Za-z]:[\\/]/;

/**
 * `path` as the backend stores it: below `home` as `~` or `~/…`, without a trailing slash. With a
 * Windows home (`C:\Users\me`) both separators match and the comparison ignores case.
 */
function tilded(path: string, home: string | null): string {
  const windows = !!home && WINDOWS_ABSOLUTE.test(home);
  const norm = (s: string) => {
    const n = windows ? s.replaceAll("\\", "/") : s;
    return n.length > 1 ? n.replace(/\/+$/, "") : n;
  };
  const p = norm(path);
  const h = home ? norm(home) : home;
  if (!h) return p;
  const same = (a: string, b: string) => (windows ? a.toLowerCase() === b.toLowerCase() : a === b);
  if (same(p, h)) return "~";
  const head = p.slice(0, h.length + 1);
  return same(head, `${h}/`) ? `~${p.slice(h.length)}` : p;
}

/** `roots` with `dir` appended, unless it is already listed (`~/…` and absolute spellings match). */
export function withRoot(
  roots: readonly string[],
  dir: string,
  home: string | null = null,
): string[] {
  const seen = roots.map((r) => tilded(r, home));
  return seen.includes(tilded(dir, home)) ? [...roots] : [...roots, dir];
}

export const WORKSPACE_GROUP: HxSettingsGroup = {
  id: "workspace",
  title: "Workspace",
  order: 100,
};

/** The templates of the custom items, by item. */
export interface WorkspaceTemplates {
  readonly explorerRoots: TemplateRef<unknown>;
  readonly spaces: TemplateRef<unknown>;
  readonly layouts: TemplateRef<unknown>;
  readonly snippets: TemplateRef<unknown>;
  readonly repoGroups: TemplateRef<unknown>;
  readonly sourceRoots: TemplateRef<unknown>;
  readonly boardLanes: TemplateRef<unknown>;
  readonly hiddenEntries: TemplateRef<unknown>;
  readonly schedules: TemplateRef<unknown>;
  readonly keyboard: TemplateRef<unknown>;
  readonly trustedProjects: TemplateRef<unknown>;
}

/** The values of the toggle items; `set` saves at once. */
export interface WorkspaceToggles {
  readonly showHidden: Toggle;
  readonly fileLinksOpen: {
    readonly get: () => string;
    readonly set: (value: string) => Promise<void>;
  };
  readonly paletteSource: (source: "scripts" | "skills") => Toggle;
  readonly schedulesPaused: Toggle;
}

interface Toggle {
  readonly get: () => boolean;
  readonly set: (value: boolean) => Promise<void>;
}

/**
 * A custom item without a label (the template renders its own headings). `keywords` are the texts
 * inside the template: the search cannot read them. `template` is read when the item is shown.
 */
function custom(
  id: string,
  keywords: readonly string[],
  template: () => TemplateRef<unknown>,
): HxCustomSettingItem {
  return {
    id,
    kind: "custom",
    label: "",
    keywords,
    get template() {
      return template();
    },
  };
}

/** The pages of the Workspace group, in their order. */
export function workspacePages(
  templates: () => WorkspaceTemplates,
  toggles: WorkspaceToggles,
): HxSettingsPage[] {
  const editor = (
    id: keyof WorkspaceTemplates,
    itemId: string,
    keywords: readonly string[],
  ): HxSettingsSection => ({
    id: "editor",
    items: [custom(itemId, keywords, () => templates()[id])],
  });

  const explorer: HxSettingsSection[] = [
    {
      id: "folders",
      title: "Folders",
      description:
        "The folders the Explorer view starts from; folders under your home are saved as ~/….",
      items: [
        custom(
          "explorer-roots",
          ["Explorer folders", "Add folder"],
          () => templates().explorerRoots,
        ),
        {
          id: "show-hidden",
          kind: "toggle",
          label: "Show hidden folders",
          ...toggles.showHidden,
        },
      ],
    },
    {
      id: "file-links",
      title: "File links",
      items: [
        {
          id: "file-links-open",
          kind: "segmented",
          label: "Open file links in",
          description:
            "What Cmd/Ctrl+click on a file path in a terminal opens: the link menu with your external editor, or the pane editor at the line.",
          options: [
            { value: "external", label: "External editor" },
            { value: "pane-editor", label: "Pane editor" },
          ],
          ...toggles.fileLinksOpen,
        },
      ],
    },
  ];
  const spaces = [
    editor("spaces", "spaces", [
      "Space templates",
      "Template",
      "Add template",
      "Import template",
      "Name",
      "Directory",
      "Remote",
      "Agent",
      "Model",
      "Layout",
    ]),
  ];
  const layouts = [
    editor("layouts", "layouts", [
      "Named layouts",
      "New layout",
      "Duplicate",
      "Tabs",
      "Add tab",
      "Indent",
      "Outdent",
      "Terminal",
      "Split tree",
      "Place",
      "Preview",
    ]),
  ];
  const snippets = [
    editor("snippets", "snippets", ["Add snippet", "Label", "Text", "Send to", "Press Enter"]),
  ];
  const repoGroups = [
    editor("repoGroups", "repo-groups", ["Add group", "Repository groups", "Add repository"]),
  ];
  const sourceRoots = [
    editor("sourceRoots", "source-roots", ["Add source root", "Source roots", "Provider"]),
  ];
  const boardLanes = [
    editor("boardLanes", "board-lanes", ["Board lanes", "New lane", "Start", "Add lane"]),
  ];
  const palette: HxSettingsSection[] = [
    {
      id: "sources",
      title: "Detected sources",
      description:
        "The command palette lists the scripts of package.json and the skills of a repository as detected entries. Turn a source off to hide its tab and its entries, or hide single entries from the palette (Shift+Delete or the Hide button). Nothing is written to the repository.",
      items: PALETTE_SOURCES.map((source) => ({
        id: `palette-source-${source.id}`,
        kind: "toggle" as const,
        label: `Show ${source.label.toLowerCase()} in the palette`,
        ...toggles.paletteSource(source.id),
      })),
    },
    editor("hiddenEntries", "hidden-entries", ["Hidden entries"]),
  ];
  const schedules: HxSettingsSection[] = [
    {
      id: "pause",
      items: [
        {
          id: "schedules-paused",
          kind: "toggle",
          label: "Pause all schedules",
          ...toggles.schedulesPaused,
        },
      ],
    },
    editor("schedules", "schedules", ["Next", "Last", "Cron"]),
  ];
  const keyboard = [editor("keyboard", "keyboard", ["Record", "Reset", "Clear", "Unbound"])];
  const trusted = [editor("trustedProjects", "trusted-projects", ["Revoke"])];

  const pages: [string, string, boolean, readonly HxSettingsSection[]][] = [
    ["explorer", "Explorer", false, explorer],
    ["spaces", "Templates", true, spaces],
    ["layouts", "Layouts", true, layouts],
    ["snippets", "Snippets", true, snippets],
    ["repo-groups", "Repository groups", true, repoGroups],
    ["source-roots", "Source roots", true, sourceRoots],
    ["board-lanes", "Board lanes", true, boardLanes],
    ["palette", "Palette", true, palette],
    ["schedules", "Schedules", true, schedules],
    ["keyboard", "Keyboard", true, keyboard],
    ["trusted-projects", "Trusted projects", false, trusted],
  ];
  return pages.map(([id, title, wide, sections], order) => ({
    id,
    group: WORKSPACE_GROUP.id,
    title,
    order,
    wide,
    sections: () => sections,
  }));
}

/**
 * The Workspace group of the settings view: registers its pages while it exists and holds the templates
 * of their custom items. Renders nothing itself.
 */
@Component({
  selector: "app-workspace-settings",
  imports: [
    HxButton,
    HxMessage,
    HxTooltip,
    LayoutsEditor,
    PaletteEditor,
    SchedulesEditor,
    ShortcutsEditor,
    RepoGroupsEditor,
    SourceRootsEditor,
    BoardLanesEditor,
    SnippetsEditor,
    SpaceTemplatesEditor,
  ],
  templateUrl: "./workspace-settings.html",
  styleUrl: "./workspace-settings.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class WorkspaceSettings {
  private readonly store = inject(SettingsStore);
  private readonly bridge = inject(TauriBridge);
  private readonly visibility = inject(PaletteVisibility);
  private readonly schedules = inject(Schedules);

  /** Static queries: helix reads the templates in the first change detection. */
  @ViewChild("explorerRoots", { static: true })
  private explorerRootsTemplate!: TemplateRef<unknown>;
  @ViewChild("spaces", { static: true })
  private spacesTemplate!: TemplateRef<unknown>;
  @ViewChild("layouts", { static: true })
  private layoutsTemplate!: TemplateRef<unknown>;
  @ViewChild("snippets", { static: true })
  private snippetsTemplate!: TemplateRef<unknown>;
  @ViewChild("repoGroups", { static: true })
  private repoGroupsTemplate!: TemplateRef<unknown>;
  @ViewChild("sourceRoots", { static: true })
  private sourceRootsTemplate!: TemplateRef<unknown>;
  @ViewChild("boardLanes", { static: true })
  private boardLanesTemplate!: TemplateRef<unknown>;
  @ViewChild("hiddenEntries", { static: true })
  private hiddenEntriesTemplate!: TemplateRef<unknown>;
  @ViewChild("schedulesList", { static: true })
  private schedulesTemplate!: TemplateRef<unknown>;
  @ViewChild("keyboard", { static: true })
  private keyboardTemplate!: TemplateRef<unknown>;
  @ViewChild("trustedProjects", { static: true })
  private trustedProjectsTemplate!: TemplateRef<unknown>;

  protected readonly settings = this.store.settings;
  protected readonly writeError = this.store.writeError;
  /** The repositories whose project file is trusted, sorted. */
  protected readonly trustedRoots = computed(() =>
    Object.keys(this.settings().trustedProjects).sort((a, b) => a.localeCompare(b)),
  );

  constructor() {
    const registry = inject(HxSettingsRegistry);
    const pages = workspacePages(() => this.templates(), {
      showHidden: {
        get: () => this.settings().explorerShowHidden,
        set: (show) => this.store.setExplorerShowHidden(show),
      },
      fileLinksOpen: {
        get: () => this.settings().fileLinksOpen,
        set: async (value) => {
          const open = value === "pane-editor" ? "pane-editor" : "external";
          await this.store.write(
            { fileLinksOpen: open },
            "the file links option",
            "set_file_links_open",
            { open },
          );
        },
      },
      paletteSource: (source) => ({
        get: () => this.settings().palette[source],
        set: async (shown) => void (await this.visibility.setSource(source, shown)),
      }),
      schedulesPaused: {
        get: () => this.schedules.list().paused,
        set: async (paused) => void (await this.schedules.setPaused(paused)),
      },
    });
    const undo = [
      registry.registerGroup(WORKSPACE_GROUP),
      ...pages.map((page) => registry.registerPage(page)),
    ];
    inject(DestroyRef).onDestroy(() => undo.reverse().forEach((remove) => remove()));
    // "New space layout" is the layout `default` of the Layouts page (#855).
    registry.retire("space-layout", "layouts");
  }

  private templates(): WorkspaceTemplates {
    return {
      explorerRoots: this.explorerRootsTemplate,
      spaces: this.spacesTemplate,
      layouts: this.layoutsTemplate,
      snippets: this.snippetsTemplate,
      repoGroups: this.repoGroupsTemplate,
      sourceRoots: this.sourceRootsTemplate,
      boardLanes: this.boardLanesTemplate,
      hiddenEntries: this.hiddenEntriesTemplate,
      schedules: this.schedulesTemplate,
      keyboard: this.keyboardTemplate,
      trustedProjects: this.trustedProjectsTemplate,
    };
  }

  /** Adds a folder chosen in the native picker to `explorer.roots`. */
  protected async addRoot(): Promise<void> {
    const dir = await this.bridge.pickDirectory();
    if (dir)
      await this.store.setExplorerRoots(
        withRoot(this.settings().explorerRoots, dir, this.settings().home),
      );
  }

  protected removeRoot(index: number): void {
    const roots = this.settings().explorerRoots;
    if (roots.length > 1) void this.store.setExplorerRoots(roots.filter((_, i) => i !== index));
  }

  protected moveRoot(index: number, delta: number): void {
    void this.store.setExplorerRoots(moved(this.settings().explorerRoots, index, delta));
  }

  protected revokeProject(root: string): void {
    void this.store.revokeProject(root);
  }
}
