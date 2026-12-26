import { NgTemplateOutlet } from "@angular/common";
import {
  ChangeDetectionStrategy,
  Component,
  Input,
  DestroyRef,
  ElementRef,
  HostListener,
  computed,
  effect,
  inject,
  signal,
  untracked,
  ViewChild,
} from "@angular/core";
import {
  HxButton,
  HxSelectButton,
  HxField,
  HxInput,
  HxMessage,
  HxTooltip,
} from "@gravionlabs/helix-ui";
import { EditorTabs } from "../core/editor-tabs";
import { ExternalEditor, joinPath } from "../core/external-editor";
import { ContextMenu } from "../ui/context-menu/context-menu";
import { plainGroups } from "../ui/context-menu/menu-model";
import { UiState } from "../core/ui-state";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import { sectionsOf, splitPath } from "./change-sections";
import {
  CHANGES_SCOPES,
  CLASS_RULES,
  FILE_CLASSES,
  effectiveLayout,
  type DiffJump,
  type DiffLayout,
  Changes,
  operationLabel,
  operationName,
  statusLetter,
  type ChangedFile,
  type ChangesScope,
} from "./changes";
import { CombinedDiff } from "./combined-diff";
import { CommentsPanel } from "./comments-panel";
import { ConflictView } from "./conflict-view";
import { DiffEditor } from "./diff-editor";
import type { FindingMark } from "./comment-extension";
import {
  Findings,
  countLines,
  findingComment,
  lineCounts,
  mapFindings,
  type IndexedFinding,
} from "./findings";
import { FindingsPanel } from "./findings-panel";
import { Guide } from "./guide";
import { GuidePanel } from "./guide-panel";
import { ImageDiff } from "./image-diff";
import { ConflictResolve } from "./conflict-resolve";
import { LineComments } from "./line-comments";
import { CreatePullRequest } from "./pull-request";
import { PullRequestDialog } from "./pull-request-dialog";
import {
  ReviewThreads,
  mapThreads,
  threadComment,
  type ReviewThread,
  type ThreadComment,
  type ThreadState,
} from "./review-threads";
import { ReviewThreadsPanel } from "./review-threads-panel";
import { ageText } from "../github/pull-badges";
import { LoadingRows } from "../ui/loading/loading-rows";

const SCOPE_LABEL: Record<ChangesScope, string> = {
  base: "Base",
  uncommitted: "Uncommitted",
};

/** Starts the id of a thread marker; finding ids are positions, so the two never collide. */
const THREAD_MARK = "thread:";

/**
 * The Changes editor tab of one directory (space or worktree): the changed files on the left and
 * the diff of the selected one on the right, inline or side by side.
 */
@Component({
  selector: "app-changes-view",
  imports: [
    LoadingRows,
    ConflictView,
    DiffEditor,
    CombinedDiff,
    CommentsPanel,
    FindingsPanel,
    GuidePanel,
    ReviewThreadsPanel,
    ImageDiff,
    HxButton,
    HxTooltip,
    HxSelectButton,
    ContextMenu,
    DialogShell,
    PullRequestDialog,
    NgTemplateOutlet,
    HxField,
    HxInput,
    HxMessage,
  ],
  providers: [
    Changes,
    LineComments,
    ConflictResolve,
    Findings,
    Guide,
    CreatePullRequest,
    ReviewThreads,
  ],
  templateUrl: "./changes-view.html",
  styles: `
    :host {
      flex: 1;
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
      font-size: var(--h-font-size-xs);
      background: var(--h-content-background);
      color: var(--h-text-color);
    }
    header {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: var(--h-space-3);
      padding: var(--h-space-2) var(--h-space-3);
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .base {
      display: flex;
      align-items: baseline;
      gap: var(--h-space-1);
    }
    .label,
    .count {
      color: var(--h-text-muted-color);
    }
    .ref {
      font-family: var(--font-mono);
    }
    .spacer {
      flex: 1;
    }
    .add {
      color: var(--term-ansi-2);
    }
    .del {
      color: var(--term-ansi-1);
    }
    .classes {
      display: inline-flex;
      gap: var(--h-space-1);
    }
    .class {
      display: inline-flex;
      gap: var(--h-space-1);
    }
    .totals {
      display: inline-flex;
      gap: calc(var(--h-space-1) * 1.5);
    }
    .body {
      flex: 1;
      display: flex;
      min-height: 0;
    }
    .side {
      display: flex;
      flex-direction: column;
      width: 280px;
      min-width: 160px;
      min-height: 0;
      border-right: 1px solid var(--h-content-border-color);
    }
    .list-switch {
      align-self: flex-start;
      margin: var(--h-space-1) var(--h-space-2);
    }
    .files {
      flex: 1;
      margin: 0;
      padding: 0;
      min-height: 0;
      overflow: auto;
    }
    .section-head {
      display: flex;
      align-items: center;
      gap: calc(var(--h-space-1) * 1.5);
      padding: calc(var(--h-space-1) * 0.5) var(--h-space-1);
      position: sticky;
      top: 0;
      background: var(--h-content-background);
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .tag {
      color: var(--h-text-muted-color);
    }
    .file {
      display: flex;
      align-items: center;
      gap: calc(var(--h-space-1) * 1.5);
      padding: calc(var(--h-space-1) * 0.75) var(--h-space-2);
      cursor: pointer;
    }
    .file.selected {
      background: var(--h-content-hover-background);
    }
    .file.picked {
      outline: 1px solid var(--h-content-border-color);
      outline-offset: -1px;
      background: var(--h-content-hover-background);
    }
    .actions {
      display: none;
      gap: calc(var(--h-space-1) * 0.5);
    }
    .file:hover .actions,
    .file:focus-within .actions,
    .files:focus .file.selected .actions {
      display: inline-flex;
    }
    .file:hover .stat,
    .file:focus-within .stat {
      display: none;
    }
    .discard-list {
      max-height: 160px;
      overflow: auto;
      margin: 0 0 var(--h-space-2);
      padding-left: calc(var(--h-space-1) * 4.5);
      font-family: var(--font-mono);
    }
    .status {
      width: 14px;
      text-align: center;
      font-family: var(--font-mono);
      font-weight: 600;
    }
    .path {
      flex: 1;
      min-width: 0;
      display: flex;
      gap: calc(var(--h-space-1) * 1.5);
      white-space: nowrap;
    }
    .name {
      flex: 0 1 auto;
      min-width: 4ch;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    .dir {
      flex: 1 1 0;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      color: var(--h-text-muted-color);
    }
    .stat {
      display: inline-flex;
      gap: var(--h-space-1);
      font-family: var(--font-mono);
      color: var(--h-text-muted-color);
    }
    .diff {
      flex: 1;
      min-width: 0;
      display: flex;
      flex-direction: column;
      min-height: 0;
    }
    .diff app-diff-editor {
      flex: 1;
    }
    .operation {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      padding: calc(var(--h-space-1) * 1.5) var(--h-space-3);
      border-bottom: 1px solid var(--h-content-border-color);
      background: var(--h-content-hover-background);
    }

    .operation .hint {
      flex: 1;
      min-width: 0;
      color: var(--h-text-muted-color);
    }

    .operation strong {
      margin-right: auto;
    }

    .git {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      padding: calc(var(--h-space-1) * 1.5) var(--h-space-3);
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .git hx-field {
      flex: 1;
      min-width: 0;
    }
    .message {
      resize: vertical;
    }
    .result {
      margin: 0;
      padding: var(--h-space-1) var(--h-space-3);
      max-height: 120px;
      overflow: auto;
      white-space: pre-wrap;
      font-family: var(--font-mono);
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .result.failed {
      color: var(--status-error);
    }
    .findings-note {
      margin: 0;
      padding: var(--h-space-1) var(--h-space-3);
      color: var(--term-ansi-3);
      border-bottom: 1px solid var(--h-content-border-color);
    }
    .findings-note.invalid {
      color: var(--status-error);
    }
    .note.large {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: var(--h-space-2);
    }
    .note,
    .empty,
    .problem {
      margin: auto;
      max-width: 420px;
      text-align: center;
      color: var(--h-text-muted-color);
    }
    .problem {
      color: var(--status-error);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ChangesView {
  protected readonly changes = inject(Changes);
  protected readonly lineComments = inject(LineComments);
  protected readonly resolver = inject(ConflictResolve);
  protected readonly findings = inject(Findings);
  protected readonly guide = inject(Guide);
  protected readonly pullRequest = inject(CreatePullRequest);
  protected readonly threads = inject(ReviewThreads);
  private readonly ui = inject(UiState);
  private readonly externalEditor = inject(ExternalEditor);
  private readonly tabs = inject(EditorTabs);
  /** The line the last click on a line number of the diff picked, and its file (#1002). */
  private lastLine: { path: string; line: number } | null = null;
  protected readonly menuAt = signal<{
    path: string;
    x: number;
    y: number;
  } | null>(null);
  protected readonly menuGroups = plainGroups([
    { id: "open-in-editor", label: "Open in editor" },
    { id: "preview", label: "Preview" },
  ]);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  /** The latest `n`/`p` press, handed to the diff as an input (a new object each time). */
  protected readonly jump = signal<DiffJump | null>(null);

  /**
   * The directory whose changes the tab shows. A decorator input (set into a signal) because the
   * specs run without Angular's compiler transform, which signal inputs need.
   */
  protected readonly path = signal("");
  @Input({ required: true }) set dir(dir: string) {
    this.path.set(dir);
  }

  /**
   * "Refresh all" of a multi-repo tab (#1439) bumps this; each bump reads the list again. A
   * decorator input for the same reason as `dir`.
   */
  @Input() set refreshToken(token: number) {
    if (token > 0) void this.changes.refresh();
  }

  /** The line counts of the shown files, as far as they are known. */
  private readonly counts = computed(() => {
    const path = this.changes.selected();
    const content = this.changes.content();
    // A file shown without a diff (binary, too large) cannot hold markers.
    let selected: { path: string; lines: number } | null = null;
    // In the combined diff `content` belongs to the file last opened in the single view, not to
    // the file in view: every section keeps the unknown line count of its file.
    if (this.all()) selected = null;
    else if (path && content?.state === "text") selected = { path, lines: countLines(content.new) };
    else if (path && content) selected = { path, lines: 0 };
    // The guide opens files the class filter hides: the open one keeps its markers.
    const shown = this.changes.files();
    const open = selected ? this.changes.selectedFile() : undefined;
    const files = open && !shown.includes(open) ? [...shown, open] : shown;
    return lineCounts(files, selected);
  });
  /** The findings split into markers of the open diff and "Other findings". */
  protected readonly mapped = computed(() => mapFindings(this.findings.all(), this.counts()));
  /** The review threads split into markers of the open diff and "Other review threads". */
  protected readonly mappedThreads = computed(() => mapThreads(this.threads.all(), this.counts()));
  protected readonly marks = computed<FindingMark[]>(() => this.marksFor(this.changes.selected()));
  /**
   * The findings and then the review threads of one file as markers (a function: every section of
   * the combined diff asks).
   */
  protected readonly marksFor = (path: string | null): FindingMark[] => {
    const added = this.findings.added();
    if (!path) return [];
    const findings: FindingMark[] = (this.mapped().located.get(path) ?? []).map(
      ({ id, finding }) => ({
        id,
        start: finding.line as number,
        end: Math.max(finding.line as number, finding.endLine ?? (finding.line as number)),
        severity: finding.severity,
        title: finding.title,
        why: finding.why,
        added: added.has(id),
      }),
    );
    const states = this.threadStates();
    const threads = (this.mappedThreads().located.get(path) ?? []).map((t): FindingMark => {
      const end = t.line as number;
      const by = (c: ThreadComment) =>
        `@${c.author ?? "ghost"} · ${ageText(c.createdAt, Date.now())}`;
      const [first, ...replies] = t.comments;
      return {
        id: `${THREAD_MARK}${t.id}`,
        // A range that started on the removed side can start below its end.
        start: Math.min(t.startLine ?? end, end),
        end,
        severity: "thread",
        title: by(first),
        // The first comment stands under the title; each reply names its own author.
        why: [first.body, ...replies.map((c) => `${by(c)}\n${c.body}`)].join("\n\n"),
        added: states.has(t.id),
      };
    });
    return [...findings, ...threads];
  };

  /** The file of the diff when its new side is editable: a working tree file that is not deleted. */
  protected readonly editPath = computed(() => {
    const selected = this.changes.selected();
    const file = this.changes.allFiles().find((f) => f.path === selected);
    return file && file.status !== "deleted" && !this.changes.forced().has(file.path)
      ? joinPath(this.path(), file.path)
      : null;
  });
  protected readonly scopeOptions = CHANGES_SCOPES.map((value) => ({
    value,
    label: SCOPE_LABEL[value],
  }));
  protected readonly statusLetter = statusLetter;
  protected readonly listOptions = [
    { value: "files", label: "Files" },
    { value: "guide", label: "Guide" },
  ];
  /** The guide to show in place of the file list; null shows the files. */
  protected readonly shownGuide = computed(() =>
    this.changes.listMode() === "guide" ? this.guide.file() : null,
  );
  /** The current reference of the guide; reading the same guide again does not change it. */
  private readonly currentRef = computed(
    () => {
      const at = this.changes.guideAt();
      return at ? this.guide.file()?.steps[at.step]?.refs[at.ref] : undefined;
    },
    { equal: (a, b) => a?.file === b?.file && a?.line === b?.line },
  );
  /** The line the diff of the selected file scrolls to; a new object each time it is chosen. */
  protected readonly reveal = computed(() => {
    // Also a click on the current reference reveals it again.
    this.changes.guideAt();
    const ref = this.currentRef();
    return ref && ref.file === this.changes.selected() ? { line: ref.line ?? 1 } : null;
  });
  protected readonly classes = FILE_CLASSES;
  protected readonly classRules = CLASS_RULES;
  protected readonly split = splitPath;
  protected readonly sections = computed(() => sectionsOf(this.changes.files()));
  /** The files a Discard waits to confirm. */
  protected readonly discarding = signal<ChangedFile[] | null>(null);

  /** Width of the tab; unknown (no resize observer) counts as wide. */
  private readonly width = signal(Number.POSITIVE_INFINITY);
  protected readonly chosen = this.ui.changesLayout;
  protected readonly layout = computed<DiffLayout>(() =>
    effectiveLayout(this.chosen(), this.width()),
  );
  protected readonly narrow = computed(() => this.layout() !== this.chosen());
  protected readonly layoutOptions = computed(() => [
    { value: "inline", label: "Inline", disabled: false },
    { value: "split", label: "Side by side", disabled: this.narrow() },
  ]);

  constructor() {
    // Opening the tab (it is created when it gets focus) reads the changes.
    effect(() => {
      const dir = this.path();
      if (!dir) return;
      this.lineComments.follow(dir);
      untracked(() => void this.changes.follow(dir));
    });
    // Every read of the changes (open, refresh button, finished agent) reads the findings too.
    effect(() => {
      this.findings.follow(this.path());
      if (this.changes.list()) untracked(() => void this.findings.refresh());
    });
    // And the review guide, the same way.
    effect(() => {
      this.guide.follow(this.path());
      if (this.changes.list()) untracked(() => void this.guide.refresh());
    });
    // The branch may have been pushed or got a pull request: read the state with every list.
    effect(() => {
      if (this.changes.list()) untracked(() => void this.pullRequest.load());
    });
    // Another directory never keeps the threads of the one before.
    effect(() => {
      const dir = this.path();
      untracked(() => void this.threads.refresh(dir, null));
    });
    // Every read of the pull request state reads its review threads once; never on a timer. The
    // directory is untracked: until the next read the state is still that of the one before.
    effect(() => {
      const state = this.pullRequest.state();
      const number = state?.provider === "azure-devops" ? null : (state?.existing?.number ?? null);
      untracked(() => void this.threads.refresh(this.path(), number));
    });
    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver((entries) => {
        const width = entries[0]?.contentRect.width;
        if (width !== undefined) this.width.set(width);
      });
      observer.observe(this.host.nativeElement);
      inject(DestroyRef).onDestroy(() => observer.disconnect());
    }
  }

  protected readonly chooseLine = (chosen: { path: string; line: number }): void => {
    this.lastLine = chosen;
  };

  protected openFileMenu(event: MouseEvent, path: string): void {
    event.preventDefault();
    this.menuAt.set({ path, x: event.clientX, y: event.clientY });
  }

  /** The entry of the file menu: the editor, or the preview tab (#1004). */
  protected pickMenu(id: string, path: string): void {
    if (id === "preview") this.preview(path);
    else this.openFile(path);
  }

  /** Opens the read-only preview tab of a changed file. */
  protected preview(path: string): void {
    this.menuAt.set(null);
    this.tabs.openPreview(joinPath(this.path(), path));
  }

  /** The selected file can be previewed: it is there (a deleted one is not). */
  protected canPreview(): boolean {
    const file = this.changes.selectedFile();
    return !!file && file.status !== "deleted";
  }

  /** Opens a changed file in the editor, at the picked line when it is a line of that file. */
  protected openFile(path: string): void {
    this.menuAt.set(null);
    const chosen = this.lastLine;
    const line = chosen?.path === path ? chosen.line : undefined;
    void this.externalEditor.open(joinPath(this.path(), path), line === undefined ? {} : { line });
  }

  protected openFinding(item: IndexedFinding): void {
    const { file, line } = item.finding;
    if (file) void this.externalEditor.open(joinPath(this.path(), file), line ? { line } : {});
  }

  /** "Send to agent" in a box of the diff; a thread keeps its own quote, not the editor's lines. */
  protected sendMark(id: string, quote: string): void {
    if (id.startsWith(THREAD_MARK)) {
      const thread = this.threads.all().find((t) => `${THREAD_MARK}${t.id}` === id);
      if (thread) this.sendThread(thread);
      return;
    }
    const entry = this.findings.all()[Number(id)];
    if (!entry) return;
    this.lineComments.add(findingComment(entry, quote));
    this.findings.markAdded(id);
  }

  protected sendOther(item: IndexedFinding): void {
    this.lineComments.add(findingComment(item.finding));
    this.findings.markAdded(item.id);
  }

  /** Read from the stored comments, so it holds after a restart; pending wins over sent. */
  protected readonly threadStates = computed(() => {
    const states = new Map<string, ThreadState>();
    for (const c of this.lineComments.sent()) if (c.thread) states.set(c.thread, "sent");
    for (const c of this.lineComments.pending()) if (c.thread) states.set(c.thread, "pending");
    return states;
  });

  protected sendThread(thread: ReviewThread): void {
    // A second click can arrive before the button is disabled.
    if (!this.threadStates().has(thread.id)) this.lineComments.add(threadComment(thread));
  }

  /** Every changed file in one scroll (#1322); persisted like the layout. */
  protected readonly all = this.ui.changesAll;
  @ViewChild(CombinedDiff) private combined?: CombinedDiff;

  /**
   * Opens a file from the list or the comments: in the combined diff it scrolls to its section,
   * also when it is the selected file already, and reads nothing for the hidden single view.
   */
  protected open(path: string): void {
    const combined = this.combined;
    if (this.all() && combined) {
      this.changes.selected.set(path);
      combined.scrollTo(path);
    } else void this.changes.select(path);
  }

  /** A reference of the guide: its file is opened and it becomes the current one. */
  protected openRef(at: { step: number; ref: number; file: string }): void {
    this.changes.guideAt.set({ step: at.step, ref: at.ref });
    this.openFromGuide(at.file);
  }

  /** The guide ignores the class filter, but the combined diff has no section for a hidden file. */
  protected openFromGuide(path: string): void {
    if (this.all() && !this.changes.files().some((f) => f.path === path))
      this.changes.classFilter.set(null);
    this.open(path);
  }

  protected setAll(all: boolean): void {
    this.ui.setChangesAll(all);
    // Back to one file: read the one the scroll left selected.
    if (!all) void this.changes.select(this.changes.selected(), true);
  }

  protected setLayout(layout: DiffLayout): void {
    this.ui.setChangesLayout(layout);
  }

  protected generateHint(): string {
    if (!this.changes.stagedCount()) return "Nothing is staged";
    return "Draft a Conventional Commit message from the staged diff (does not commit)";
  }

  protected commitHint(): string {
    if (!this.changes.stagedCount()) return "Nothing is staged";
    if (!this.changes.commitMessage().trim()) return "Enter a commit message";
    return "Commit the staged files";
  }

  protected title(file: ChangedFile): string {
    return file.old_path ? `${file.old_path} → ${file.path}` : file.path;
  }

  protected clickRow(event: MouseEvent, file: ChangedFile): void {
    this.changes.pick(file.path, event.shiftKey);
    this.open(file.path);
  }

  /** The open file has an unresolved merge conflict (#1327). */
  protected selectedConflicted(): boolean {
    return !!this.changes.selectedFile()?.conflicted;
  }

  protected stageSelected(): void {
    const file = this.changes.selectedFile();
    if (file) void this.changes.setStagedMany([file], true);
  }

  protected stage(file: ChangedFile): void {
    const targets = this.changes.targets(file);
    const stage = !file.staged;
    void this.changes.setStagedMany(
      targets.filter((f) => f.staged !== stage),
      stage,
    );
  }

  protected readonly operationLabel = operationLabel;
  protected readonly operationName = operationName;
  /** The Abort of a merge, rebase, cherry-pick or revert waits to confirm. */
  protected readonly abortingOperation = signal(false);

  protected confirmAbort(): void {
    this.abortingOperation.set(false);
    void this.changes.abortOperation();
  }

  /** Why Discard is off for the file (the backend refuses it too); empty when it is offered. */
  protected discardBlocked(file: ChangedFile): string {
    const op = this.changes.operation();
    if (!op || file.status === "untracked") return "";
    const name = operationName(op);
    return `A ${name} is in progress, resolve the file or abort the ${name} first`;
  }

  protected askDiscard(file: ChangedFile): void {
    this.discarding.set(this.changes.targets(file).filter((f) => !this.discardBlocked(f)));
  }

  protected confirmDiscard(): void {
    const files = this.discarding();
    this.discarding.set(null);
    if (files) void this.changes.discard(files);
  }

  /** Up and Down move through the file list, Escape clears the picked files. */
  protected onListKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && this.changes.picked().size) {
      event.preventDefault();
      this.changes.clearPicked();
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      void this.changes.move(event.key === "ArrowDown" ? 1 : -1);
    }
  }

  /**
   * `n` and `p` walk the references of the guide while it is shown, else they jump to the next and
   * previous change of the open diff.
   */
  @HostListener("keydown", ["$event"])
  protected onKey(event: KeyboardEvent): void {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.key !== "n" && event.key !== "p") return;
    if (event.target instanceof HTMLElement && takesKeys(event.target)) return;
    event.preventDefault();
    const forward = event.key === "n";
    if (!this.shownGuide()) {
      this.jump.set({ step: forward ? "next" : "previous" });
      return;
    }
    const stop = this.guide.move(forward ? 1 : -1);
    if (stop) this.openRef(stop);
  }
}

/** A text field, or a button other than a row of the guide list: `n` and `p` are not for the tab. */
function takesKeys(target: HTMLElement): boolean {
  if (target.closest("input, select, textarea")) return true;
  // The new side of an editable diff is a text field too.
  if (target.closest('[contenteditable="true"]:not([aria-readonly="true"])')) return true;
  return !!target.closest("button") && !target.closest("app-guide-panel");
}
