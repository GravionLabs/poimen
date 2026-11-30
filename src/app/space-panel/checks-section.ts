import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxMessage, HxTag, HxTooltip } from "@gravionlabs/helix-ui";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { errorText, ghErrorOf, type DetailCheck, type PullDetail } from "../github/pulls";
import { prState } from "../sidebar/pr-chip";
import { Icon, type IconName } from "../ui/icon/icon";
import { LoadingRows } from "../ui/loading/loading-rows";
import { ActiveSpace } from "./active-space";

/** The shape of each result: the state is also written out, so it is never color alone. */
const ICONS: Record<DetailCheck["state"], IconName | null> = {
  passing: "checkPassed",
  failing: "checkFailed",
  pending: "checkPending",
  skipped: null,
};

/** What was last read of one pull request. */
interface Read {
  url: string;
  checks: DetailCheck[] | null;
  error: string | null;
}

/** The log of a check is its details page; only a web address is opened. */
export function logUrl(check: DetailCheck): string | null {
  return check.state === "failing" && check.url && /^https?:\/\//i.test(check.url)
    ? check.url
    : null;
}

/**
 * The Checks section of the space panel (#1427): the pull request of the branch of the space's
 * directory (`SpacesStore.pulls`) and its check runs (`github_pull_detail`). The runs are read
 * again when the head commit, the state or a check count of the pull request changes; the section
 * itself never polls. Read-only.
 */
@Component({
  selector: "app-space-panel-checks",
  imports: [HxButton, HxMessage, HxTag, HxTooltip, Icon, LoadingRows],
  templateUrl: "./checks-section.html",
  styleUrl: "./checks-section.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ChecksSection {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly space = inject(ActiveSpace).space;

  private readonly dir = computed(() => this.space()?.cwd ?? "");
  protected readonly pull = computed(() => this.store.pulls().get(this.dir()));
  protected readonly state = computed(() => {
    const pull = this.pull();
    return pull ? prState(pull) : null;
  });
  /** A new value means the check runs may differ from the ones read. */
  private readonly version = computed(() => {
    const p = this.pull();
    if (!p) return null;
    return JSON.stringify([this.dir(), p.url, p.headSha, p.state, p.isDraft, p.checks]);
  });

  private readonly read = signal<Read | null>(null);
  /** The read of the shown pull request; `null` until it arrived. */
  protected readonly current = computed(() => {
    const read = this.read();
    return read && read.url === this.pull()?.url ? read : null;
  });
  protected readonly icons = ICONS;
  protected readonly logUrl = logUrl;
  private run = 0;

  constructor() {
    effect(() => {
      if (this.version()) untracked(() => void this.refresh());
    });
  }

  protected async refresh(): Promise<void> {
    const pull = this.pull();
    const root = this.dir();
    if (!pull || !root) return;
    const run = ++this.run;
    try {
      const detail = await this.bridge.invoke<PullDetail>("github_pull_detail", {
        root,
        number: pull.number,
      });
      if (run === this.run) this.read.set({ url: pull.url, checks: detail.checks, error: null });
    } catch (err) {
      if (run !== this.run) return;
      const error = ghErrorOf(err);
      this.read.set({
        url: pull.url,
        checks: null,
        error: typeof error === "string" ? error : errorText(error),
      });
    }
  }

  protected open(url: string): void {
    void this.bridge.openUrl(url);
  }
}
