import { levelPrefix } from "./issue-tree";
import type { Issue } from "./issues";
import { DEFAULT_LEADING_LABELS, childLabel, leadingLabel } from "./leading-labels";

/** The form for a new issue (#341): level label and title prefix follow the parent, both editable. */
export interface IssueForm {
  repo: string;
  root: string;
  parent: { number: number; title: string } | null;
  title: string;
  body: string;
  labels: string[];
  milestone: string | null;
  /** `body` shown rendered. */
  previewing: boolean;
}

/** A blank form, or one for a sub-issue of `parent` with the leading label after the parent's. */
export function newIssueForm(
  repo: string,
  root: string,
  parent: Pick<Issue, "number" | "title" | "labels"> | null,
  leading = DEFAULT_LEADING_LABELS,
): IssueForm {
  const level = parent
    ? childLabel(leadingLabel(parent.labels, leading)?.name ?? null, leading)
    : null;
  return {
    repo,
    root,
    parent: parent ? { number: parent.number, title: parent.title } : null,
    title: levelPrefix(level),
    body: "",
    labels: level ? [level] : [],
    milestone: null,
    previewing: false,
  };
}

/** Whether the form can be sent: a title beyond the bare prefix. */
export function formReady(form: Pick<IssueForm, "title">): boolean {
  return form.title.replace(/^\s*\[[^\]]*\]/, "").trim() !== "";
}
