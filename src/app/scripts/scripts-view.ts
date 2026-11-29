import { NgTemplateOutlet } from "@angular/common";
import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxMessage, HxTag } from "@gravionlabs/helix-ui";
import { EditorTabs } from "../core/editor-tabs";
import {
  focusedScriptSpace,
  type ScriptList,
  type ScriptRow,
  type ScriptsChanged,
} from "../core/scripts";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { LoadingRows } from "../ui/loading/loading-rows";

/**
 * The Scripts tab (#1093): the agent scripts of the focused space and of the user (ADR 0019). It
 * follows the files through `scripts_watch` and its `scripts` event. Read only.
 */
@Component({
  selector: "app-scripts-view",
  imports: [HxMessage, HxTag, LoadingRows, NgTemplateOutlet],
  templateUrl: "./scripts-view.html",
  styleUrl: "./scripts-view.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ScriptsView {
  private readonly bridge = inject(TauriBridge);
  private readonly editor = inject(EditorTabs);
  private readonly store = inject(SpacesStore);

  protected readonly space = computed(() =>
    focusedScriptSpace(
      [this.editor.lastSpaceTab(), ...this.editor.groups().map((g) => g.activeId)],
      this.store.all().spaces,
      this.store.panes(),
    ),
  );
  /** The space directory on this machine; `null` without one and for a remote space. */
  private readonly dir = computed(() => {
    const space = this.space();
    return space && !space.remote ? (space.dir ?? null) : null;
  });

  protected readonly list = signal<ScriptList | null>(null);
  protected readonly error = signal<string | null>(null);

  private run = 0;

  constructor() {
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<ScriptsChanged>("scripts", (event) => {
        if (event.dir === this.dir()) void this.read();
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    effect((onCleanup) => {
      const dir = this.dir();
      untracked(() => {
        this.list.set(null);
        this.error.set(null);
        void this.bridge.invoke("scripts_watch", { dir });
        void this.read();
      });
      onCleanup(() => void this.bridge.invoke("scripts_unwatch", { dir }));
    });
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
    });
  }

  private async read(): Promise<void> {
    const dir = this.dir();
    const run = ++this.run;
    try {
      const list = await this.bridge.invoke<ScriptList>("scripts_list", { dir });
      if (run !== this.run) return;
      this.list.set(list);
      this.error.set(null);
    } catch (e) {
      if (run !== this.run) return;
      this.list.set(null);
      this.error.set(e instanceof Error ? e.message : String(e));
    }
  }

  protected title(row: ScriptRow): string {
    return row.errors.length > 0 ? row.fileName : row.name;
  }

  protected triggers(row: ScriptRow): string {
    return row.triggers.join(", ") || "none";
  }
}
