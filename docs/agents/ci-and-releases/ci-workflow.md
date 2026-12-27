# CI workflow

Read before you touch `ci.yml`, its required checks, `check:changed`, the ratchets job or the issue forms.

## Jobs

- The required checks on `main` and `release/**` are the `ci` gate and `pr-checks / PR checks`; the gate passes for skipped jobs, so a new job must be in its `needs`.
- The app crate embeds the built frontend, so a frontend change also runs the app jobs.
- On the release pull request `ci` takes over the result of the same commit on `release/next`; red, cancelled or missing is red (rerun that run or start CI there, then rerun `ci`).
  Its area jobs run only for what `main` adds to the merge.
  A rerun keeps the old merge ref: after `main` moved, close and reopen the pull request.
- The runs of `release/next` share one concurrency group, so a merge may have no run of its own: a dropped run (cancelled, no job started) says nothing about its commit; the next run covers it, as it compares with the last green ancestor.
  After a red run every later push runs the red area again until it is green, so a red base can come from several merges.
  A rerun of an older run also enters the group and drops the waiting run of the newest commit: rerun or start that one afterwards.
- A push to `release/next` runs only the changed areas; a new advisory (`cargo-deny`) or a mistake in the path rules may show first on `main`, where all of them run.
- Pull requests restore the cargo caches and save none, or their copies push those of `release/next` out of the 10 GB of the repository.
- The ratchets job needs the full history, because each baseline is compared with the one at the merge base.

## Local check of changed paths

`pnpm check:changed` passing does not mean CI passes; only CI finds:

- a failure of `ng build` that `ngc --noEmit` misses (bundling, budgets);
- a spec that reads a file with `readFileSync` instead of importing it (contrast, lint and usage specs), when only that file changed;
- a spec that reached a deleted or renamed file in a way `ngc` and `tsc` do not check.

## Issue forms

- `bug_internal.yml` renders the body of a PBI, so `planner refine` can read it.
- A form cannot set a milestone: run `github-milestone assign` after creating the issue.
