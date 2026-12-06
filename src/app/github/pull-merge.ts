import type { PullDetail } from "./pulls";

export type MergeMethod = "squash" | "merge" | "rebase";

export const MERGE_METHOD_LABELS: Record<MergeMethod, string> = {
  squash: "Squash and merge",
  merge: "Create a merge commit",
  rebase: "Rebase and merge",
};

/** The pending merge confirmation of the detail pane. */
export interface MergeDraft {
  method: MergeMethod;
  deleteBranch: boolean;
  /** "Merge when ready": GitHub merges once the requirements are met. */
  auto: boolean;
}

export type Actionable = Pick<PullDetail, "state" | "viewerCanUpdate">;

/** Whether the merge control is shown at all: open, writable, and a method the repository allows. */
export function canMerge(detail: Actionable & Pick<PullDetail, "mergeMethods">): boolean {
  return detail.viewerCanUpdate && detail.state === "OPEN" && detail.mergeMethods.length > 0;
}

/** "Merge when ready" is offered on an open, non-draft pull request without auto-merge when the repository allows it. */
export function canAutoMerge(
  detail: Actionable &
    Pick<PullDetail, "mergeMethods" | "isDraft" | "autoMergeAllowed" | "autoMerge">,
): boolean {
  return (
    canMerge(detail) && !detail.isDraft && detail.autoMergeAllowed && detail.autoMerge === null
  );
}

/** "Cancel auto-merge" is offered while an auto-merge is on and the viewer may update. */
export function canCancelAutoMerge(detail: Actionable & Pick<PullDetail, "autoMerge">): boolean {
  return detail.viewerCanUpdate && detail.state === "OPEN" && detail.autoMerge !== null;
}

/** The method a merge starts with: squash when allowed, else the first the repository allows. */
export function defaultMergeMethod(allowed: readonly MergeMethod[]): MergeMethod | null {
  return allowed.includes("squash") ? "squash" : (allowed[0] ?? null);
}
