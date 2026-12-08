import { orgRoot } from "../core/org-tab";
import {
  ChangeDetectionStrategy,
  Component,
  HostListener,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import {
  changesDir,
  EditorTabs,
  flowPane,
  paneEditorPane,
  previewPath,
  spaceOfTab,
  tabKind,
  tabKindIcon,
} from "../core/editor-tabs";
import { chatPane } from "../core/chat-tab-id";
import { fileName } from "../file-preview/preview-model";
import { Icon, type IconName } from "../ui/icon/icon";
import { SpacesStore } from "../core/spaces-store";
import { AzurePulls } from "../github/azure-pulls";
import { paneTitle } from "../core/snapshot";
import { Keymap } from "../core/keymap";
import { parseChord } from "../core/shortcuts";
import { holdKey, stepIndex, switchList, touch } from "./recent-order";

interface Switching {
  ids: string[];
  index: number;
  /** `KeyboardEvent.key` of the held modifier; releasing it selects. */
  hold: string | null;
}

/**
 * Ctrl+Tab (#1006): cycles the tabs of the window in most-recently-used order while the modifier is
 * held, shows the order in a small list and selects on release. UI state only.
 */
@Component({
  selector: "app-recent-tabs",
  imports: [Icon],
  templateUrl: "./recent-tabs.html",
  styleUrl: "./recent-tabs.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class RecentTabs {
  private readonly editor = inject(EditorTabs);
  private readonly keymap = inject(Keymap);
  private readonly store = inject(SpacesStore);
  private readonly azure = inject(AzurePulls);

  private order: string[] = [];
  private readonly state = signal<Switching | null>(null);
  protected readonly list = computed(() => this.state()?.ids ?? null);
  protected readonly index = computed(() => this.state()?.index ?? 0);

  constructor() {
    effect(() => {
      const id = this.editor.activeId();
      if (id && untracked(() => this.state()) === null) this.order = touch(this.order, id);
    });
  }

  private titleOf(id: string): string {
    const pane = this.store.panes().get(id);
    return pane ? paneTitle(this.store.all(), pane) : id;
  }

  protected label(id: string): string {
    switch (tabKind(id)) {
      case "settings":
        return "Settings";
      case "github":
        return this.azure.only() ? "Azure DevOps" : "GitHub";
      case "deliver":
        return "Runs";
      case "scripts":
        return "Scripts";
      case "agents":
        return "Agents";
      case "board":
        return "Board";
      case "space":
        return `Space: ${spaceOfTab(id)}`;
      case "changes":
        return `Changes: ${changesDir(id)?.split("/").filter(Boolean).pop() ?? ""}`;
      case "org":
        return `Organization: ${orgRoot(id)?.split("/").filter(Boolean).pop() ?? ""}`;
      case "preview":
        return this.editor.previewTitles().get(id) ?? fileName(previewPath(id) ?? "");
      case "editor":
        return `Editor: ${this.titleOf(paneEditorPane(id) ?? id)}`;
      case "chat":
        return `Chat: ${this.titleOf(chatPane(id) ?? id)}`;
      case "flow":
        return `Flow: ${this.titleOf(flowPane(id) ?? id)}`;
      default:
        return this.titleOf(id);
    }
  }

  /** The icon of the tab kind, the same as in the tab bar (#1466). */
  protected icon(id: string): IconName | undefined {
    return tabKindIcon(id);
  }

  private openIds(): string[] {
    return this.editor.groups().flatMap((g) => g.tabs.map((t) => t.paneId));
  }

  @HostListener("window:keydown", ["$event"])
  protected onKeyDown(event: KeyboardEvent): void {
    const current = this.state();
    if (current && event.key === "Escape") {
      event.preventDefault();
      this.state.set(null);
      return;
    }
    const target = event.target instanceof Element ? event.target : null;
    const action = this.keymap.match(event, target?.closest(".xterm") != null);
    if (action !== "recentTab" && action !== "recentTabBack") return;
    event.preventDefault();
    const delta = action === "recentTab" ? 1 : -1;
    if (current) {
      this.state.set({ ...current, index: stepIndex(current.index, delta, current.ids.length) });
      return;
    }
    const ids = switchList(this.order, this.openIds());
    if (ids.length < 2) return;
    const chord = parseChord(this.keymap.shortcuts()[action], this.keymap.mac);
    const hold = chord ? holdKey(chord) : null;
    const index = stepIndex(0, delta, ids.length);
    if (hold === null) {
      // No modifier to release (a plain key): select at once.
      this.editor.activate(ids[index]);
      return;
    }
    this.state.set({ ids, index, hold });
  }

  @HostListener("window:keyup", ["$event"])
  protected onKeyUp(event: KeyboardEvent): void {
    const current = this.state();
    if (!current || event.key !== current.hold) return;
    this.state.set(null);
    const id = current.ids[current.index];
    if (this.openIds().includes(id)) this.editor.activate(id);
  }

  @HostListener("window:blur")
  protected cancel(): void {
    this.state.set(null);
  }
}
