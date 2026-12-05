// The repositories of a multi-repo task space (ADR 0029, #1439): the server keeps the record on the
// space, the app only reads it. A space with fewer than two entries is an ordinary one.
import type { BranchPull } from "./branch-pull";
import type { RepoInfo } from "./repo-info";

/** One entry of `Space.repos`: a worktree of the task folder. */
export interface SpaceRepo {
  owner: string;
  repo: string;
  /** The worktree's absolute directory. */
  path: string;
  branch: string;
  base?: string;
}

/** The repositories of a space when it is a multi-repo one, else `undefined`. */
export function multiRepos(
  space: { repos?: readonly SpaceRepo[] } | undefined,
): readonly SpaceRepo[] | undefined {
  const repos = space?.repos;
  return repos && repos.length > 1 ? repos : undefined;
}

/** What the space card shows of one repository of a multi-repo space. */
export interface RepoState {
  repo: SpaceRepo;
  /** The checked-out branch, else the recorded one. */
  branch: string;
  dirty?: number;
  ahead?: number;
  behind?: number;
  pr?: BranchPull;
}

/** The state of each repository of a multi-repo space from the repo and pull maps. */
export function repoStates(
  repos: readonly SpaceRepo[],
  infos: ReadonlyMap<string, RepoInfo>,
  pulls: ReadonlyMap<string, BranchPull>,
): RepoState[] {
  return repos.map((repo) => {
    const info = infos.get(repo.path);
    return {
      repo,
      branch: info?.branch ?? repo.branch,
      dirty: info?.dirty ?? undefined,
      ahead: info?.ahead ?? undefined,
      behind: info?.behind ?? undefined,
      pr: pulls.get(repo.path),
    };
  });
}

/** The `repoStates` field of a space node: set for a multi-repo space only. */
export function repoStatesOf(
  space: { repos?: readonly SpaceRepo[] },
  infos: ReadonlyMap<string, RepoInfo>,
  pulls: ReadonlyMap<string, BranchPull>,
): { repoStates?: RepoState[] } {
  const repos = multiRepos(space);
  return repos ? { repoStates: repoStates(repos, infos, pulls) } : {};
}
