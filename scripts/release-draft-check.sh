#!/usr/bin/env bash
# Fails unless the release of <tag> is still the draft of this run: a draft that names GITHUB_SHA. release.yml runs it
# before a job uploads. A later run for the same version takes the draft over (tauri/draft-release), and "Re-run failed
# jobs" on the earlier run would then mix its files into that draft, or change the published release.
# Usage: release-draft-check.sh <tag>   (env: GH_TOKEN, GITHUB_REPOSITORY, GITHUB_SHA)
set -euo pipefail

tag=${1:?usage: release-draft-check.sh <tag>}
state="$(gh release view "$tag" --json isDraft,targetCommitish --jq '"\(.isDraft) \(.targetCommitish)"' --repo "$GITHUB_REPOSITORY")"
if [ "$state" != "true $GITHUB_SHA" ]; then
  echo "::error::$tag is not the draft of this run any more (draft and commit: $state, this run: $GITHUB_SHA). A later run took the version over or published it; nothing is uploaded." >&2
  exit 1
fi
