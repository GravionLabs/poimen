# Task spaces over several repositories

Some work spans more than one repository: an API and its client, a library and the apps that use it. A **multi-repo task** puts that work into one space. poimen creates a task folder with one git worktree per repository, all on the same branch, and opens the folder as a space. An agent started there sees every repository as a sibling directory, so it can read and edit them side by side.

## How a task space is laid out

The task folder lives in your tasks directory and holds one worktree per repository:

```text
~/Source/.poimen-tasks/            tasks directory (tasksDir)
└── feat-1234-login/              task folder: the space's directory
    ├── .poimen-task.json         the task record
    ├── billing-api/              worktree of acme/billing-api on feat/1234-login
    └── web-client/               worktree of acme/web-client on feat/1234-login
```

| Part | Where it comes from |
|---|---|
| Tasks directory | `tasksDir` in your `config.json`. Without it, `.poimen-tasks` in the directory of `reposDir` before its first placeholder: with the default `reposDir` (`~/Source/{owner}/{repo}`) that is `~/Source/.poimen-tasks` |
| Task folder | The branch name made safe as a folder name: `feat/1234-login` becomes `feat-1234-login`. If the folder exists, poimen adds `-2`, `-3` and so on |
| Repository folder | The repository name, for example `billing-api`. Two repositories with the same name get `<owner>-<repo>` |
| Worktree | A git worktree of your clone of the repository. The clone itself stays where it is; the task folder never holds a clone |
| `.poimen-task.json` | The task's name, folder, branch and each repository with its path, branch and base |

Each worktree is on the task's branch:

- A local branch of that name that already exists is checked out as it is.
- Otherwise poimen creates the branch, without tracking, from the base you give for that repository. Without a base it runs `git fetch origin` and branches from the default branch of `origin`.
- A branch that is already checked out in another worktree is an error.

To put the task folders elsewhere, set `tasksDir` in `~/.config/poimen/config.json`. It must be an absolute path or start with `~`:

```json
{
  "tasksDir": "~/tasks"
}
```

## Repository groups

A **repository group** is a named list of repositories that belong together. Starting a task from a group lists its repositories for you. Groups are your own list: poimen does not discover them, and a repository may be in several groups.

<Screenshot src="repo-groups-dark.png" light="repo-groups-light.png" alt="Settings, page Repository groups: the groups checkout and platform with their repositories, each with the buttons Start task…, Edit and Remove" caption="Repository groups in the settings (demo data, follows the site theme)." />

### Create a group in the settings

1. Open **Settings > Workspace > Repository groups**.
2. Choose **Add group**.
3. Type a **Name**.
4. Under **Add repository**, type `owner/repo` and choose **Add**. Repeat for every repository.
5. Choose **Save group**.

Beside each entry the page says when it is **not cloned**, **not owner/repo** or **path is not this clone**. An entry that is not cloned stays in the group; poimen clones it when you start a task.

### Create a group from a folder

If your repositories already sit side by side in one folder:

1. Open the **Explorer** in the activity bar.
2. Right-click the folder that holds the repositories (not a repository itself).
3. Choose **Create repository group…**.
4. The dialog lists the git repositories directly in the folder, all checked. Uncheck the ones you do not want and change the **Name** if you like. It starts as the folder name.
5. Choose **Create group**.

A repository without a GitHub `origin` is listed as "no GitHub origin, not offered": a group names repositories as `owner/repo`.

### In the config file

Groups are stored as `repoGroups` in `~/.config/poimen/config.json`. A group never stores a path: each entry is found as the clone of `owner/repo` (see [Where the clones are](#where-the-clones-are)).

```json
{
  "repoGroups": [
    { "name": "checkout", "repos": ["acme/billing-api", "acme/web-client"] },
    { "name": "platform", "repos": ["acme/billing-api", "acme/infra"] }
  ]
}
```

A malformed group or a second group with the same name is left out with a warning; the rest loads.

## Start a multi-repo task

<Screenshot src="multi-repo-task-dark.png" light="multi-repo-task-light.png" alt="The dialog Start multi-repo task with a branch name, two repositories each with a base field and a Remove button, the field Add repository and the button Start task" caption="Start multi-repo task: one branch over two repositories (demo data, follows the site theme)." />

1. Open the dialog in one of these ways:
   - **Start multi-repo task…** in the command palette.
   - **Start task…** beside a group under **Settings > Workspace > Repository groups**. Its repositories are listed already.
   - **Start multi-repo task…** in the Explorer menu of a folder that holds repositories. The repositories with a GitHub `origin` are listed already.
2. Type the **Branch**, for example `feat/1234-login`. It is also the name of the task and of its folder.
3. Check the repositories. Add one with **Add repository** (`owner/repo`) and **Add**, add all of a group with **Repository group**, or take one out with **Remove**. A task needs at least two repositories.
4. Optional: type a base per repository (a branch or a commit). Leave it blank for the repository's default branch.
5. Optional: type an **Issue** number. The space then links the issue, and its terminals get `POIMEN_ISSUE` and `POIMEN_BRANCH`.
6. Choose **Start task**.

poimen finds or clones every repository first, then creates the task folder and the worktrees and opens one space on the folder, named after the branch. If one repository fails, poimen removes everything this start created (worktrees, new branches and the folder) and the dialog shows the message with the repository it concerns. An existing branch is never deleted.

If a repository has a project file with a `setup` command, the setup runs in its new worktree only when you already trusted that repository (see [The project file](/guide/project-file)). An untrusted repository runs nothing.

## Working in the task space

The space's directory is the task folder. Agents and shells start there, so `ls`, search and relative paths reach all repositories. You change, commit and push each repository in its own folder, and open one pull request per repository.

The **space card** in the sidebar has a line for each repository: its name and branch, the number of changed files, the commits ahead and behind, and its pull request.

The **Changes tab** of the task folder has a section for each repository, each with its own files, diff, comments, review threads of its pull request and commit. Run **Show Changes** in the command palette while a pane in the task folder is focused.

- **Refresh all** reads every repository again.
- **Create pull requests...** opens one pull request for each repository whose branch is pushed and has none yet. You type one title and description; each pull request goes into its own repository's base and links the others. poimen does not push for you.

When poimen starts an agent inside the worktree of one repository of a task (for example through the MCP tool `start_agent`), it adds the other worktrees of the task as directories the agent may reach. This works with harnesses that have such a flag: Claude Code and Copilot CLI (`--add-dir`).

## Where the clones are

A task needs a clone of each repository. poimen looks for it and clones a missing one with `gh repo clone`:

1. Below a [source root](#source-roots) for the repository's owner: `<root>/<repo>`.
2. Otherwise at `reposDir` of your config, by default `~/Source/{owner}/{repo}`.

An existing clone is fetched (`git fetch origin`). A directory at that path that is not a clone of the repository is never written into: the start stops and names the path.

## Source roots

A **source root** is a directory that holds the repositories of one GitHub owner or one Azure DevOps project. Through it poimen knows the provider and organization of everything below, lists the organization's repositories and clones missing ones into the root.

### Define a source root

1. Open the **Explorer** and right-click the folder, for example `~/src/acme`.
2. Choose **Define as source root**.
3. Pick the **Provider**: **GitHub** or **Azure DevOps**.
4. Type the **URL**: `https://github.com/<owner>` or `https://dev.azure.com/<organization>/<project>`.
5. Choose **Save root**.

**Settings > Workspace > Source roots** lists the roots, with **Add source root**, **Edit** and **Remove**. Roots belong to the machine: settings export and import leave them out. In the config file they are `sourceRoots`:

```json
{
  "sourceRoots": [
    { "path": "~/src/acme", "provider": "github", "url": "https://github.com/acme" },
    { "path": "~/src/contoso", "provider": "azure-devops", "url": "https://dev.azure.com/contoso/Shop" }
  ]
}
```

When roots are nested, the longest matching path wins. Matching is by whole folder names: `~/src/acme` does not cover `~/src/acme2`.

### Clone into a root

1. In the Explorer, right-click the source root.
2. Choose **Repositories…**. The dialog lists the repositories of the owner or project; filter them by name.
3. Choose **Clone** beside a repository. It is cloned to `<root>/<repo>` and opens as a space. A cloned one shows **Cloned** and **Open**.

GitHub repositories are cloned with `gh repo clone`, Azure DevOps repositories with `git clone` of the repository's HTTPS URL. **Organization view** in the same menu lists the repositories of the root with branch and state, a **Clone** button per missing one, and **Fetch all**.

### A root and `origin`

For a clone that exists, its `origin` remote decides the provider, organization and repository, whatever root it lies below. The root only fills in what is missing: a folder that is not a repository, a repository that is not cloned yet, a clone without `origin`. poimen never rewrites a remote or moves a clone.

Azure DevOps needs the Azure CLI with its extension (`az extension add --name azure-devops`) and `az login`; GitHub needs `gh auth login`. poimen stores no token.

## Cleaning up

When the work is done, remove the task as a whole:

1. Right-click the space in the sidebar and choose **Clean up task…**. For the space of the focused pane, **Clean up merged tasks** in the command palette does the same.
2. The dialog shows the state of each repository: whether the branch's pull request is merged, how many commits are on no remote branch, and whether a `teardown` of its project file runs first.
3. Choose **Remove task**.

poimen runs each trusted `teardown`, closes the space and removes the worktrees, the task record and the task folder. The clones stay.

The button reads **Remove anyway** when something needs your consent:

- A branch is not merged, or poimen cannot read its merge state.
- A worktree has commits on no remote branch. Its branch then stays in the clone.
- A repository has a `teardown` in a project file you did not trust, or a [sandboxed agent](/guide/sandbox#what-the-sandbox-does-not-cover) worked in its worktree. It does not run.

Nothing is removed, and the dialog names the reason, when a worktree has uncommitted changes, is locked or is on another branch, when the task folder holds other files, or when the space has terminals both inside and outside the folder.

A task space you created before poimen kept the list of repositories has no **Clean up task…**. Remove its worktrees with `git worktree remove` in each clone.

## When something goes wrong

| What you see | What to do |
|---|---|
| **Start task** stays disabled | List at least two repositories and type a valid branch name (no spaces, `..`, `~`, `^`, `:`, `?`, `*`, `[` or `\`) |
| "Use owner/repo" under **Add repository** | Type the repository as `owner/repo`, for example `acme/billing-api` |
| "the branch … is already checked out at …" | Another worktree has the branch. Use another branch name, or remove that worktree first |
| "origin has no default branch (refs/remotes/origin/HEAD); give a base" | Type a base for that repository, or run `git remote set-head origin --auto` in its clone |
| "the base … is not a commit of this repository" | Correct the base, or leave it blank for the default branch |
| "… exists and is not a git clone" (or "is a git clone without an origin") | Something else is at the clone path. Move it away, or set `reposDir` or a source root so the clone goes elsewhere |
| "tasksDir … must be an absolute path or start with ~" | Change `tasksDir` in `config.json` to an absolute path or one that starts with `~` |
| "the setup command failed" | A trusted `setup` of one repository failed and the start was rolled back. Fix the setup, or start without trusting that project file |
| A group entry shows **not cloned** | Nothing to do: it is cloned when you start a task. Or clone it from its source root |
| A clone from Azure DevOps fails with an authentication message | Run `az login`, or set up the git credential helper for `dev.azure.com` |
