import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  effect,
  inject,
  output,
  signal,
  viewChild,
} from "@angular/core";
import {
  CommandPalette as Palette,
  type PaletteItem,
  type PoimenCommand,
} from "../core/command-palette";
import type { PrAction } from "../github/pulls";
import { EditorTabs } from "../core/editor-tabs";
import { BOARD_TAB } from "../core/board-tab";
import { SpaceBoardMove } from "../core/space-board-move";
import { SnippetRunner } from "../core/snippets";
import type { PaletteEntry } from "../core/project-entries";
import { ScriptRuns } from "../core/script-runs";
import { GhAwCloudDialog } from "../gh-aw-cloud-dialog/gh-aw-cloud-dialog";
import { SafeOutputsDialog } from "../safe-outputs-dialog/safe-outputs-dialog";
import { ScriptInputsDialog } from "../script-inputs-dialog/script-inputs-dialog";
import {
  HxButton,
  HxTag,
  HxField,
  HxInput,
  HxList,
  HxListRow,
  HxTooltip,
} from "@gravionlabs/helix-ui";
import { palettePosition, PALETTE_MAX_HEIGHT } from "./palette-position";
import { titleParts } from "./title-parts";

/** The command palette dialog: type to filter, arrows to move, Enter to run, Escape to close. */
@Component({
  selector: "app-command-palette",
  imports: [
    GhAwCloudDialog,
    SafeOutputsDialog,
    ScriptInputsDialog,
    HxButton,
    HxTag,
    HxField,
    HxInput,
    HxList,
    HxListRow,
    HxTooltip,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./command-palette.html",
  styleUrl: "./command-palette.css",
})
export class CommandPalette {
  protected readonly palette = inject(Palette);
  private readonly tabs = inject(EditorTabs);
  private readonly snippets = inject(SnippetRunner);
  private readonly scriptRuns = inject(ScriptRuns);
  private readonly board = inject(SpaceBoardMove);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  /** A poimen command was chosen; the host runs it. */
  readonly commandChosen = output<PoimenCommand["id"]>();
  /** A command or preset of the project file was chosen. */
  readonly entryChosen = output<PaletteEntry>();
  /** An agent action of the GitHub view was chosen (its id). */
  readonly agentActionChosen = output<string>();
  /** A write on the open pull request was chosen. */
  readonly prActionChosen = output<PrAction>();
  private readonly field = viewChild<ElementRef<HTMLInputElement>>("field");

  /** Top-left corner of the popup, centred on the editor area. */
  protected readonly position = signal({ left: 0, top: 0 });

  /** The editor area, or null while no tab is open (it then only shows the empty-state hint). */
  private editorArea(): Element | null {
    return this.tabs.openIds().size > 0 ? document.querySelector(".editor-area") : null;
  }

  private place(): void {
    const area = this.editorArea()?.getBoundingClientRect() ?? null;
    this.position.set(
      palettePosition(
        area,
        { width: window.innerWidth, height: window.innerHeight },
        PALETTE_MAX_HEIGHT,
      ),
    );
  }

  constructor() {
    effect((onCleanup) => {
      if (!this.palette.isOpen()) return;
      this.place();
      const place = () => this.place();
      window.addEventListener("resize", place);
      const area = this.editorArea();
      const observer = area ? new ResizeObserver(place) : null;
      if (area) observer?.observe(area);
      onCleanup(() => {
        window.removeEventListener("resize", place);
        observer?.disconnect();
      });
    });
    effect(() => {
      if (this.palette.isOpen()) this.field()?.nativeElement.focus();
    });
    effect(() => {
      this.palette.selected();
      if (!this.palette.isOpen()) return;
      queueMicrotask(() =>
        this.host.nativeElement
          .querySelector(".hx-list-row-selected")
          ?.scrollIntoView({ block: "nearest" }),
      );
    });
  }

  /** The title of a row as runs of text; matched characters are flagged for highlighting. */
  protected parts(title: string, positions: readonly number[]): { text: string; hit: boolean }[] {
    return titleParts(title, positions);
  }

  protected type(event: Event): void {
    this.palette.setQuery((event.target as HTMLInputElement).value);
  }

  protected key(event: KeyboardEvent): void {
    if (event.key === "ArrowDown") this.palette.move(1);
    else if (event.key === "ArrowUp") this.palette.move(-1);
    else if (event.key === "Tab") this.palette.stepTab(event.shiftKey ? -1 : 1);
    else if (event.key === "Enter") {
      const item = this.palette.current();
      if (item) this.run(item);
    } else if (event.key === "Escape") this.palette.close();
    else if (event.key === "Delete" && event.shiftKey) this.hide(this.palette.current());
    else return;
    event.preventDefault();
  }

  /** Hides a detected entry for its repository (a no-op for any other row). */
  protected hide(item: PaletteItem | undefined): void {
    if (item?.detected) void this.palette.hideDetected(item);
  }

  protected run(item: PaletteItem): void {
    if (item.disabled) return;
    this.palette.recordRun(item);
    this.palette.close();
    if (item.snippet) void this.snippets.run(item.snippet, this.palette.activePane());
    else if (item.moveToLane) {
      const spaceId = this.palette.activePane()?.space_id;
      if (spaceId) void this.board.moveSpace(spaceId, item.moveToLane);
    } else if (item.command === "openSpaceBoard") this.tabs.openPinned(BOARD_TAB);
    else if (item.prAction) this.prActionChosen.emit(item.prAction);
    else if (item.agentActionId) this.agentActionChosen.emit(item.agentActionId);
    else if (item.agentScript) this.scriptRuns.startFocused(item.agentScript);
    else if (item.entry) this.entryChosen.emit(item.entry);
    else if (item.detected) this.entryChosen.emit(item.detected);
    else this.commandChosen.emit(item.command);
  }
}
