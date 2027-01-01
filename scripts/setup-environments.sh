#!/usr/bin/env bash
# Creates or updates the GitHub environments of the release workflows (docs/releasing.md, "Environments"):
#   signing-main  APPLE_* and TAURI_SIGNING_*; admits main only, no reviewer
#   signing       APPLE_*, TAURI_SIGNING_* and IOS_*; admits main and release/next; a run waits for the reviewer
#   ci-app        CI_APP_ID and CI_APP_PRIVATE_KEY; admits main and release/next
# Each admits only branches that release. Sets no secret. Needs gh with admin rights on the repository.
set -euo pipefail

repo="${1:-GravionLabs/poimen}"
reviewer=$(gh api "users/${repo%%/*}" --jq .id)

apply() {
  local name="$1" reviewers="$2" path="repos/$repo/environments/$1" present branch
  shift 2
  echo "Environment $name"
  gh api --method PUT "$path" --input - >/dev/null <<<"{
    \"reviewers\": $reviewers,
    \"deployment_branch_policy\": {\"protected_branches\": false, \"custom_branch_policies\": true}
  }"
  present=$(gh api "$path/deployment-branch-policies" --jq '.branch_policies[].name')
  for branch in "$@"; do
    grep -qxF "$branch" <<<"$present" ||
      gh api --method POST "$path/deployment-branch-policies" -f name="$branch" -f type=branch >/dev/null
  done
  gh api "$path/deployment-branch-policies" --jq '.branch_policies[] | "  admits \(.type) \(.name)"'
}

apply signing-main "[]" main
apply signing "[{\"type\": \"User\", \"id\": $reviewer}]" main release/next
apply ci-app "[]" main release/next
