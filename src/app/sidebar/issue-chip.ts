// The issue chip of a space with a linked issue (#1478): the issue icon and the number.
import type { SpaceIssue } from "../core/space-issue";

/** What the chip says beyond its number. */
export interface IssueChip {
  /** The accessible name. */
  label: string;
}

/** The text of the chip. */
export function issueText(issue: SpaceIssue): string {
  return `#${issue.number}`;
}

export function issueChip(issue: SpaceIssue): IssueChip {
  return { label: `Open issue ${issueText(issue)}` };
}

/** Tooltip of the `issue` token. */
export function issueTooltip(issue: SpaceIssue): string {
  return `Issue ${issueText(issue)}: ${issue.url}`;
}
