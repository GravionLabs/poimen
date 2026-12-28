# Agent sandbox: the boundary

Read before you touch what a sandboxed process can make poimen do: its socket and requests (`poimen-server/src/sandbox/access.rs`), git outside the sandbox, the hidden sockets.

- A repository names programs in its configuration, and git outside the sandbox runs them.
  So each start records what it may write (`sandbox_roots`, kept until the repository is gone), and poimen's git (`git_command`) opens a repository there only through a git directory whose `config` the profile denied from the first start on; a repository made inside a sandbox shows no git state.
  In a sandboxed worktree poimen's git runs no hooks, also not for a commit from the Changes tab: a hook usually starts files of the worktree.
  In the user's checkout of the same repository only `commit` and `push` run them; any other call may bring files of a branch the agent wrote.
- Whoever starts something in a repository reads the records at its edge and passes them on (`git_with`, `could_write`): the server those of its own directory, the app and the console those of the user.
  They say what was recorded when they were read, so read them again after a step that waits (a fetch, a teardown): a sandbox may have started meanwhile.
  Records that cannot be read stay an error all the way; turning it into empty records would trust everything.
- The profile denies the files of a git directory that name programs or another configuration.
- A worktree of such a repository is removed by poimen itself (`worktree_remove`), without `git worktree prune`, which also forgets a worktree on a drive that is not mounted.
- The trust in a project file covers its commands, not the files they start: teardown and cleanup command do not run where a sandboxed agent could write.
- What poimen writes at a path an agent could have led elsewhere (a new worktree, `info/exclude`, the worker marker) goes through `worktree_dir::place_of`.
  `git rev-parse --git-path` prints a path after following links, so it hides one.
- A submodule has its own configuration and `.gitmodules` overrides `diff.ignoreSubmodules`, so only the flag `--ignore-submodules=dirty` keeps `status` and `diff` out; `git add` has no such flag, which is why staging uses `update-index`.
- A sandboxed process gets a socket of its own (`sandbox/access.rs`), never the server's: its connection is the sandbox, whatever `POIMEN_TERMINAL_ID` says.
  What it starts is a `sandbox-run` the server starts, not a line typed into a shell: such a shell would stay outside once the line ended.
  For the same reason it types into no terminal but those, also not into its own.
- The sandbox of a start gets the directory the server decided (`--root`), never one found again from `cwd`: the caller can put a link there in between.
- The command's variables go behind the `--` of `sandbox-run`: before it, `PATH` or `LD_PRELOAD` would act outside.
- On Linux the directory of the server's socket is hidden as a whole: the sockets of the PTY hosts beside it take input without the server, and a mask on the socket file alone is gone when a restarted server makes a new one.
  The directory of a sandbox's own socket stays the same over a restart, since the sandbox has it mounted.
- On macOS sockets are allowed by path, so nobody may put another one there: the directory is write-protected.
- The end of a sandbox forgets the session its agent reported; a resume would type a value chosen inside into the shell outside.
- On Linux every unix socket is reachable, so those that start programs or type into them are hidden one by one: the session bus and systemd (`systemd-run --user`), tmux, X11, Docker, Podman, the shared ssh connections of poimen (a command through one runs on the remote machine).
  The directories of tmux and of those connections are made when absent, because a path that does not exist cannot be hidden.
  Also the 1Password app's and its SSH agent's are kept out by hiding the `op` program and its directories, not by socket rules.
