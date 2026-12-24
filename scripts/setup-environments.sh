#!/usr/bin/env bash
# Creates or updates the GitHub environments of the release workflows (docs/releasing.md, "Environments"):
#   signing  APPLE_* and TAURI_SIGNING_*; a run waits for the reviewer
#   ci-app   CI_APP_ID and CI_APP_PRIVATE_KEY
# Both admit only the branches that release. Sets no secret. Needs gh with admin rights on the repository.
set -euo pipefail

repo="${1:-GravionLabs/poimen}"
branches=(main release/next)
reviewer=$(gh api "users/${repo%%/*}" --jq .id)

apply() {
  local name="$1" reviewers="$2" path="repos/$repo/environments/$1" present branch
  echo "Environment $name"
  gh api --method PUT "$path" --input - >/dev/null <<<"{
    \"reviewers\": $reviewers,
    \"deployment_branch_policy\": {\"protected_branches\": false, \"custom_branch_policies\": true}
  }"
  present=$(gh api "$path/deployment-branch-policies" --jq '.branch_policies[].name')
  for branch in "${branches[@]}"; do
    grep -qxF "$branch" <<<"$present" ||
      gh api --method POST "$path/deployment-branch-policies" -f name="$branch" -f type=branch >/dev/null
  done
  gh api "$path/deployment-branch-policies" --jq '.branch_policies[] | "  admits \(.type) \(.name)"'
}

apply signing "[{\"type\": \"User\", \"id\": $reviewer}]"
apply ci-app "[]"
