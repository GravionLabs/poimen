import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  Input,
  computed,
  effect,
  inject,
  output,
  signal,
} from "@angular/core";
import { SpaceActions, type TrustRequest } from "../core/space-actions";
import { EditorTabs } from "../core/editor-tabs";
import { SpacesStore } from "../core/spaces-store";
import { PaneActions } from "../core/pane-actions";
import { TauriBridge } from "../core/tauri";
import { isGithubUrl } from "../github/pulls";
import { draftSlot } from "../core/editor-drafts";
import { HxButton, HxInput, HxField, HxInputGroup, HxMessage } from "@gravionlabs/helix-ui";
import { ProjectLayouts } from "./project-layouts";
import {
  EMPTY_FORM,
  formOf,
  patchOf,
  rebaseDraft,
  sameForm,
  type ConfigForm,
  type FieldError,
  type ProjectDraft,
  type ProjectFile,
  type SaveOutcome,
} from "./config";
import { activityText, overviewRows, spaceDirectory, spacePullUrl } from "./overview";

/**
 * The overview of one space as an editor tab: its panes with kind, label, session status and
 * actions, plus the space actions. Everything is read from the store, so it follows the backend.
 */
@Component({
  selector: "app-space-overview",
  imports: [ProjectLayouts, HxButton, HxInput, HxField, HxInputGroup, HxMessage],
  templateUrl: "./space-overview.html",
  styleUrl: "./space-overview.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SpaceOverview {
  private readonly spaceId = signal("");
  @Input({ required: true }) set space(id: string) {
    this.spaceId.set(id);
  }

  /** Bumped by the host to scroll to the configuration section (gear icon). */
  private readonly nonce = signal(0);
  @Input() set configNonce(n: number) {
    this.nonce.set(n);
  }

  /** Show the Output panel for a pane. */
  readonly outputRequested = output<string>();
  /** Show a directory in the explorer. */
  readonly explorerRequested = output<string>();
  /** Delete (close) the space. */
  readonly deleteRequested = output<string>();

  private readonly store = inject(SpacesStore);
  private readonly editor = inject(EditorTabs);
  private readonly paneActions = inject(PaneActions);
  private readonly bridge = inject(TauriBridge);
  private readonly spaceActions = inject(SpaceActions);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  protected readonly node = computed(() =>
    this.store.spaces().find((s) => s.workspace.space_id === this.spaceId()),
  );
  protected readonly rows = computed(() => {
    const n = this.node();
    return n ? overviewRows(n) : [];
  });
  protected readonly pullUrl = computed(() => {
    const n = this.node();
    return n ? spacePullUrl(n) : undefined;
  });
  protected readonly directory = computed(() => {
    const n = this.node();
    return n ? spaceDirectory(n) : undefined;
  });

  /** The project file of this space; a space on the same directory keeps its own draft. */
  protected readonly kept = draftSlot<ProjectDraft>("project-config", {
    entry: () => JSON.stringify([this.spaceId(), this.directory() ?? ""]),
  });
  private readonly loaded = signal<ConfigForm>({ ...EMPTY_FORM });
  protected readonly form = computed(() => this.kept()?.form ?? this.loaded());
  protected readonly name = draftSlot<string>("space-name", { entry: () => this.spaceId() });
  protected readonly nameError = signal<string | null>(null);
  protected readonly fileError = signal<string | null>(null);
  protected readonly fieldErrors = signal<FieldError[]>([]);
  protected readonly trust = signal<TrustRequest | null>(null);
  protected readonly status = signal<string | null>(null);
  protected readonly fileExists = signal(false);

  /** What the layout editor found wrong (empty while it is not shown or the tabs are fine). */
  protected readonly problems = signal<FieldError[]>([]);

  constructor() {
    effect(() => {
      const dir = this.directory();
      if (dir) void this.load(dir);
    });
    effect(() => {
      if (this.nonce() > 0 && this.node()) {
        queueMicrotask(() =>
          this.host.nativeElement.querySelector("#config")?.scrollIntoView?.({ block: "start" }),
        );
      }
    });
  }

  protected errorOf(field: string): string | undefined {
    return this.fieldErrors().find((e) => e.field === field)?.message;
  }

  protected setName(event: Event): void {
    const value = (event.target as HTMLInputElement).value;
    this.name.set(value === this.node()?.workspace.label ? null : value);
  }

  protected setField(field: keyof ConfigForm, event: Event): void {
    const value = (event.target as HTMLInputElement | HTMLTextAreaElement).value;
    this.change(field, value);
  }

  protected setText(field: "layout" | "presets", text: string): void {
    this.change(field, text);
  }

  private change(field: keyof ConfigForm, value: string): void {
    const draft = this.kept();
    const base = draft?.base ?? this.loaded();
    const form = { ...this.form(), [field]: value };
    const conflicts = draft?.conflicts ?? [];
    this.kept.set(sameForm(form, base) ? null : { form, base, conflicts });
    this.status.set(null);
  }

  /** Drops the unsaved values: the form shows the file again. */
  protected discard(): void {
    this.kept.set(null);
    this.fieldErrors.set([]);
    this.trust.set(null);
    this.status.set(null);
  }

  private async load(dir: string): Promise<void> {
    try {
      const file = await this.bridge.invoke<ProjectFile>("project_file", { dir });
      const { form, error } = formOf(file.text);
      this.loaded.set(form);
      // An unreadable file has no values to compare the draft with.
      const draft = this.kept();
      if (draft && !error) this.kept.set(rebaseDraft(draft, form));
      this.fileExists.set(file.exists);
      this.fileError.set(error);
      this.fieldErrors.set([]);
      this.trust.set(null);
    } catch (e) {
      this.fileError.set(String(e));
    }
  }

  protected async renameSpace(): Promise<void> {
    const n = this.node();
    const next = this.name() ?? n?.workspace.label ?? "";
    if (!n) return;
    this.nameError.set(null);
    const ok = await this.spaceActions.rename(n.workspace.space_id, next);
    if (!ok) this.nameError.set(this.spaceActions.renameError() ?? "The rename failed.");
    else this.name.set(null);
  }

  /** Saves the project file; `trusted` is the answer to an open trust question. */
  protected async save(trusted = false): Promise<void> {
    const dir = this.directory();
    if (!dir) return;
    const sent = this.form();
    const { patch, errors } = patchOf(sent);
    errors.push(...this.problems());
    this.fieldErrors.set(errors);
    this.status.set(null);
    if (errors.length > 0) return;
    const request = this.trust();
    const decision = trusted && request ? { kind: "trust", hash: request.hash } : undefined;
    try {
      const outcome = await this.bridge.invoke<SaveOutcome>("project_save", {
        dir,
        patch,
        decision,
      });
      this.fieldErrors.set(outcome.errors);
      this.trust.set(outcome.trust);
      if (outcome.saved) {
        this.fileExists.set(true);
        this.status.set("Saved to .poimen/config.json.");
        // Typed while the file was written: that stays unsaved.
        const draft = this.kept();
        if (draft) {
          const rest = sameForm(draft.form, sent);
          this.kept.set(rest ? null : { form: draft.form, base: sent, conflicts: [] });
        }
        await this.load(dir);
      }
    } catch (e) {
      this.status.set(String(e));
    }
  }

  protected cancelTrust(): void {
    this.trust.set(null);
  }

  protected activity(at: number | undefined): string {
    return activityText(at, Date.now());
  }

  protected focus(paneId: string): void {
    this.editor.open(paneId, true);
  }
  protected flow(paneId: string): void {
    this.editor.openFlow(paneId);
  }
  protected rename(paneId: string): void {
    this.paneActions.askRename(paneId);
  }
  protected close(paneId: string): void {
    this.paneActions.askClose(paneId);
  }
  /** The backend has no restart: starting an agent in the pane is the closest existing action. */
  protected restart(paneId: string): void {
    this.paneActions.askStartAgent(paneId);
  }
  protected newPane(): void {
    this.paneActions.askNew(this.spaceId());
  }
  protected openPull(): void {
    const url = this.pullUrl();
    if (url && isGithubUrl(url)) void this.bridge.openUrl(url);
  }
}
