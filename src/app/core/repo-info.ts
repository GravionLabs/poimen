/** Branch and worktree flag of a directory (answer of the `repo_info` command). */
export interface RepoInfo {
  branch: string | null;
  worktree: boolean;
  /** Canonical git common dir: the same for a repository's main checkout and its worktrees. */
  common_dir?: string;
  /** Changed plus untracked files; null/absent when unknown. */
  dirty?: number | null;
  /** Commits ahead of / behind the upstream; null/absent without upstream. */
  ahead?: number | null;
  behind?: number | null;
  /** The branch is the base branch of the repository (`git::base_ref`). */
  on_base?: boolean;
}
