import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  Input,
  ViewChild,
  afterRenderEffect,
  computed,
  effect,
  inject,
  output,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxMessage, HxTag, HxTooltip } from "@gravionlabs/helix-ui";
import { chatItems } from "../core/chat-items";
import { Machines } from "../core/machines";
import {
  flowSession,
  splitId,
  statusText,
  supportsFlow,
  transcriptEmptyText,
} from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { Subagents, atBottom, toolSummary } from "../core/transcripts";
import { PromptBar } from "../prompt-bar/prompt-bar";
import { LoadingRows } from "../ui/loading/loading-rows";
import { ChatMarkdown } from "./chat-markdown.pipe";

/**
 * How long a remote server may report agent activity without any message before it counts as too
 * old to send them: the updates of one read arrive one by one.
 */
export const OUTDATED_AFTER_MS = 1000;

/**
 * A chat editor tab (#1845): the conversation of one pane's agent, read only, with the prompt bar
 * below. It reads the transcript only: no controller, nothing sent to the terminal. It has its own
 * {@link Subagents} (its own backend watch), which stops with the tab.
 */
@Component({
  selector: "app-chat-tab",
  imports: [ChatMarkdown, HxButton, HxMessage, HxTag, HxTooltip, LoadingRows, PromptBar],
  providers: [Subagents],
  templateUrl: "./chat-tab.html",
  styleUrl: "./chat-tab.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ChatTab {
  protected readonly subagents = inject(Subagents);
  private readonly store = inject(SpacesStore);
  private readonly machines = inject(Machines);
  private readonly bridge = inject(TauriBridge);

  protected readonly id = signal("");
  /** The pane whose conversation the tab shows. A decorator input: the specs run without the compiler transform. */
  @Input({ required: true }) set paneId(value: string) {
    this.id.set(value);
  }
  /** "Show terminal" of a blocked agent: focus that terminal. */
  readonly paneChosen = output<string>();

  protected readonly pane = computed(() => this.store.panes().get(this.id()));
  /** Why the machine of a remote pane cannot be asked for its transcripts (#698). */
  protected readonly block = computed(() => this.machines.blockedReason(this.id()));
  protected readonly emptyText = computed(() =>
    transcriptEmptyText(this.pane(), "The chat", this.block()),
  );
  protected readonly machine = computed(() => splitId(this.id()).machine);
  protected readonly outdated = signal(false);
  protected readonly items = computed(() => chatItems(this.subagents.mainEntries()));
  /** The status of an agent that waits for an answer; `null` otherwise. */
  protected readonly blocked = computed(() => {
    const pane = this.pane();
    if (!pane || !supportsFlow(pane) || pane.agent_status !== "blocked") return null;
    return statusText(pane) ?? pane.agent_status;
  });
  /** The whole argument: CSS cuts the line, the tooltip has the rest. */
  protected readonly summary = (input: string) => toolSummary(input, Infinity);

  /** New messages scroll into view until the user scrolls up. */
  protected readonly following = signal(true);
  private readonly box = signal<HTMLElement | null>(null);
  @ViewChild("box") set boxRef(ref: ElementRef<HTMLElement> | undefined) {
    this.box.set(ref?.nativeElement ?? null);
  }

  private readonly session = computed(() => (this.block() ? null : flowSession(this.pane())));

  constructor() {
    effect(() => {
      this.id();
      this.session();
      untracked(() => this.follow());
    });
    // This computer's reader is part of the app; only a machine's server can be older (#1844).
    effect((onCleanup) => {
      if (!this.machine() || !this.subagents.mainEntriesMissing()) {
        this.outdated.set(false);
        return;
      }
      const timer = setTimeout(() => this.outdated.set(true), OUTDATED_AFTER_MS);
      onCleanup(() => clearTimeout(timer));
    });
    afterRenderEffect(() => {
      this.items();
      this.blocked();
      const box = this.box();
      if (box && untracked(this.following)) box.scrollTop = box.scrollHeight;
    });
  }

  /** Starts to follow the pane's session; also "Retry" after a failure. */
  protected follow(): void {
    const session = this.session();
    this.following.set(true);
    void this.subagents.follow(session ? this.id() : null, session, { mainEntries: true });
  }

  protected onScroll(): void {
    const box = this.box();
    if (box) this.following.set(atBottom(box));
  }

  protected resume(): void {
    this.following.set(true);
    const box = this.box();
    if (box) box.scrollTop = box.scrollHeight;
  }

  /** Links in an answer open in the browser, never inside the app. */
  @HostListener("click", ["$event"])
  @HostListener("auxclick", ["$event"])
  protected onLink(event: MouseEvent): void {
    const link = (event.target as HTMLElement).closest(".markdown a, .markdown area");
    if (!link) return;
    event.preventDefault();
    const href = link.getAttribute("href") ?? "";
    if (event.type === "click" && /^https?:/i.test(href)) void this.bridge.openUrl(href);
  }
}
