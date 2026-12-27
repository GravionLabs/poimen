import { signal } from "@angular/core";
import type { ChangeList } from "../changes/changes";
import { baseArgs, type PrBases } from "../changes/pr-base";
import type { TauriBridge } from "../core/tauri";
import { NO_MARKS, gitMarks, type GitMarks } from "./file-tree-model";

/**
 * The git marks of one root from `changes_list`, the source of the Changes tab, against the same
 * base: that of the branch's pull request, else the base branch. One read runs at a time; asking
 * during it reads once more afterwards.
 */
export class GitStatus {
  private readonly read = signal<{ root: string; marks: GitMarks; prefix: string } | null>(null);
  private wanted = "";
  private running = false;
  private again = false;

  constructor(
    private readonly bridge: TauriBridge,
    private readonly prBases: PrBases,
  ) {}

  /** The marks of `root`; none until they arrived and outside a repository. */
  marks(root: string): GitMarks {
    const read = this.read();
    return read?.root === root ? read.marks : NO_MARKS;
  }

  /** Where `root` lies below the top level of its repository: empty, or with a trailing `/`. */
  prefix(root: string): string {
    const read = this.read();
    return read?.root === root ? read.prefix : "";
  }

  async refresh(root: string): Promise<void> {
    if (!root) return;
    this.wanted = root;
    if (this.running) {
      this.again = true;
      return;
    }
    this.running = true;
    do {
      this.again = false;
      const dir = this.wanted;
      let marks = NO_MARKS;
      let below = "";
      try {
        const [list, prefix] = await Promise.all([
          this.prBases.of(dir).then((base) =>
            this.bridge.invoke<ChangeList>("changes_list", {
              dir,
              scope: "base",
              ...baseArgs(base),
            }),
          ),
          this.bridge.invoke<string>("repo_prefix", { dir }),
        ]);
        below = prefix ?? "";
        marks = gitMarks(list, below);
      } catch {
        // No repository, or git failed: the tree shows without colors.
      }
      this.read.set({ root: dir, marks, prefix: below });
    } while (this.again);
    this.running = false;
  }
}
