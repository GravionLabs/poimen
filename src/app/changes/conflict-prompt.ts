import { operationName, type ChangeOperation } from "./changes";
import { inline } from "./comment-prompt";

/** What the prompt names: the operation, the conflicted paths and the two sides. */
export interface ConflictPromptInput {
  operation: ChangeOperation | null;
  paths: readonly string[];
  /** The label of the current side (`HEAD`, the branch), when known. */
  current: string | null;
  /** The label of the incoming side (the merged branch, the picked commit), when known. */
  incoming: string | null;
  /** The ref the changes are compared with. */
  base: string;
}

const KEEP_BOTH =
  "Resolve every conflict by keeping the intent of both sides, not by dropping one of them. " +
  "Remove all conflict markers, then run the tests of what you changed.";

const AFTER: Record<ChangeOperation["kind"], string> = {
  merge: "Do not commit and do not abort the merge; leave the files resolved.",
  rebase:
    "Do not run `git rebase --continue` or `--abort`, and do not rebase again; leave the files resolved.",
  cherry_pick: "Do not continue or abort the cherry-pick; leave the files resolved.",
  revert: "Do not continue or abort the revert; leave the files resolved.",
};

/** The prompt that asks an agent to resolve the conflicts of `paths` of the open operation. */
export function buildConflictPrompt(input: ConflictPromptInput): string {
  const { operation, paths } = input;
  const what = operation ? `a ${operationName(operation)} in progress` : "unresolved conflicts";
  const sides =
    input.current || input.incoming
      ? [
          `Current side: ${inline(input.current ?? "HEAD")}`,
          `Incoming side: ${inline(input.incoming ?? "unknown")}`,
        ]
      : [];
  return [
    `Please resolve the merge conflicts in this worktree (${what}).`,
    "",
    paths.length === 1 ? "Conflicted file:" : "Conflicted files:",
    ...paths.map((p) => `- ${inline(p)}`),
    "",
    ...sides,
    `Changes are compared with ${inline(input.base)}.`,
    "",
    KEEP_BOTH,
    operation ? AFTER[operation.kind] : "Do not commit; leave the files resolved.",
  ].join("\n");
}
