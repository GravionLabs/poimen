// The pull request chip of the sidebar (#1431): the icon of the state, the number and the check
// result as an icon and a tint.
import type { BranchPull } from "../core/snapshot";
import { checksText } from "../github/pulls";
import type { IconName } from "../ui/icon/icon";

/** A draft is a state of an open pull request; merged and closed win over it. */
export type PrState = "open" | "draft" | "merged" | "closed";

const ICONS: Record<PrState, IconName> = {
  open: "pullRequest",
  draft: "pullRequestDraft",
  merged: "merge",
  closed: "pullRequestClosed",
};

/** The shape of each check result: the status is not color alone. */
const CHECK_ICONS: Record<BranchPull["checks"]["state"], IconName | null> = {
  passing: "checkPassed",
  failing: "checkFailed",
  pending: "checkPending",
  none: null,
};

/** What the chip draws around its number. */
export interface PrChip {
  state: PrState;
  icon: IconName;
  checks: BranchPull["checks"]["state"];
  checksIcon: IconName | null;
  /** The accessible name: what icon and tint say, in words. */
  label: string;
}

export function prState(pr: BranchPull): PrState {
  if (pr.state !== "open") return pr.state;
  return pr.isDraft ? "draft" : "open";
}

/** The text of the chip. */
export function prText(pr: BranchPull): string {
  return `#${pr.number}`;
}

export function prChip(pr: BranchPull, repo?: string): PrChip {
  const state = prState(pr);
  const checks = pr.checks.state;
  const words = [prText(pr), state, checks !== "none" && `checks ${checks}`];
  return {
    state,
    icon: ICONS[state],
    checks,
    checksIcon: CHECK_ICONS[checks],
    label: `Open pull request${repo ? ` of ${repo}` : ""}: ${words.filter(Boolean).join(", ")}`,
  };
}

/** Tooltip of the `pr` token: number, title, state and checks. */
export function prTooltip(pr: BranchPull, repo?: string): string {
  const checks = checksText(pr.checks);
  return [
    repo,
    `#${pr.number} ${pr.title} (${prState(pr)})`,
    checks && `Checks: ${pr.checks.state} (${checks})`,
  ]
    .filter(Boolean)
    .join("\n");
}
