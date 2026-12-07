// Keys and bulk-action results of the GitHub issues (kept out of issues.ts for its line limit).

/** The key of an issue over all repositories: `owner/name#number`. */
export function issueKey(repo: string, number: number): string {
  return `${repo}#${number}`;
}

/** The outcome of a bulk action: issue numbers done, and failed with the reason. */
export interface BulkResult {
  done: number[];
  failed: { number: number; error: string }[];
}

/** The one notification of a bulk action. */
export function bulkSummary(what: string, r: BulkResult): string {
  const nums = (ns: number[]) => ns.map((n) => `#${n}`).join(", ");
  let text = `Bulk ${what}: ${r.done.length} done`;
  if (r.done.length) text += ` (${nums(r.done)})`;
  if (r.failed.length) {
    text += `, ${r.failed.length} failed (${r.failed.map((f) => `#${f.number}: ${f.error}`).join("; ")})`;
  }
  return text;
}
