# Manual acceptance

Some behavior of the poimen backend can only be checked by hand, on the real operating system and
the installed package: job objects and breakaway, elevated servers, PowerShell hooks, ConPTY, the
AppImage mount, App Translocation of a moved app. CI has no desktop session, no real package mount
and no user settings of Claude Code or Copilot CLI, so these checks stay manual.

Run the checklist for every release beside the release PR, with `pnpm tauri dev` on `release/next`
(see [Running with `tauri dev`](#running-with-tauri-dev)); no pre-release (RC) is built for it
anymore (owner decision 2026-12-07). Items that need an installed package (install, signing, the
staged server, updates, the CLI of a package, the AppImage mount, Homebrew, the archives) are
checked on the published stable release after the merge; in the run before the merge mark them
**not run** (reason: package). Each section below is one OS and package. Items are numbered per
section (for example `W-S-4`) so that a result and a bug can name the exact item.

Each item lists **Steps**, **Expected** and **Source**, the issue the check comes from. When a step
names a path, use the path the app shows, not a guess.

## How to record a run

1. Note the versions: poimen (status bar), backend server version (status bar), OS and build,
   package file name with its SHA-256 (`shasum -a 256 <file>` on macOS and Linux,
   `Get-FileHash <file>` on Windows), Claude Code (`claude --version`), Copilot CLI
   (`copilot --version`).
2. For every item write **pass**, **fail** or **not run**, with the date. A not-run item needs a
   reason.
3. Keep the result with the item IDs (a comment on the release PR or the bug issues of step 4);
   no `release-test` issue is created per milestone.
4. Every gap becomes a `[Bug]` issue (`github-issue` conventions, for example
   `[Bug] fix(backend): ...`) that names the item ID and the package. Link the bug from the comment.
   An item with a gap is not **pass**.
5. The release counts as manually checked when every item is **pass** or has a linked bug.
6. The test never blocks the release PR; its gaps are bugs (step 4).

Keep the exact error text. For an elevated-server denial or a hook failure, paste the message as it
was shown.

## Running with `tauri dev`

The test before the merge runs the app of `release/next` from source on each OS:

```sh
git switch release/next && git pull
pnpm install
node scripts/prepare-sidecar.mts --dev   # once: agent-scripts beside the dev app
pnpm tauri dev
```

`cargo` builds `poimen-server` into `src-tauri/target/debug/` beside the dev app (a workspace
member, `scripts/prepare-sidecar.mts`), so the dev app starts that server when none answers. The dev build is the
stable channel: it uses the socket, the state and the settings of the installed poimen
(`~/.config/poimen/`, hook marker `# poimen-agent-hook`). To test the new server, quit the
installed poimen and stop its server first (palette **Quit poimen and stop server**); a server that
still answers is used as it is. A local build shows the version of the last release in the status
bar, so the server and the protocol shown there tell which server runs.

Items to run with `tauri dev`: U-1, G-1, G-2, the agent and hook items (M-4 to M-7 and their copies on
Windows and Linux), W-S-9 to W-S-14, M-16, M-17, W-S-20, L-D-13 and the checks a release adds. The package items run on the
published stable release (above).

### D-1 The dev app uses the server of `release/next`

- **Steps:** with the installed poimen quit and its server stopped, run `pnpm tauri dev`. Run
  `pgrep -fl poimen-server` (Windows: Task Manager).
- **Expected:** one `poimen-server` runs from `src-tauri/target/debug/`; the status bar shows the
  backend without a protocol warning. Starting the installed poimen afterwards attaches to the same
  server.
- **Source:** owner decision 2026-12-07 (no RC build).

## Unsaved files (every package)

### U-1 Closing with unsaved changes

1. Open a text file of a space in a preview tab, choose "Edit" and type.
2. Close the window; choose "Cancel". Then quit through the menu (macOS also `Cmd+Q`); choose "Save".

Expected: both ask Save, Discard or Cancel; "Cancel" keeps the app open; "Save" writes the file and quits.

## Review guide (every package)

### G-2 An agent writes a review guide

- **Steps:** in the GitHub tab open a pull request of a repository and press **Write review guide**;
  when the agent is done, open the Changes tab of the space it ran in and choose **Guide**.
- **Expected:** the agent wrote `.agents/state/guide.json` and did not commit it; the tab shows no
  note about an invalid file and lists the steps in order; a click on a reference opens the diff of
  its file.
- **Source:** #2562.

## GitHub review threads (every package)

### G-1 Unresolved review threads in the Changes tab

- **Steps:** on a branch whose open pull request on github.com has one unresolved thread on a
  changed line, one unresolved outdated thread and one resolved thread, open the Changes tab in the
  **Base** scope and press **Refresh**.
- **Expected:** the first shows below its line with author, age and text, the outdated one is listed
  under **Other review threads** and **Open on GitHub** opens it in the browser, the resolved one is
  not shown. With a `github.hosts` host at hand the same holds there.
- **Steps:** with an agent running in the worktree, press **Send to agent** on the first thread, then
  **Send to agent** of the Comments panel.
- **Expected:** the agent's prompt holds the file, the lines, the code, the author and the line that
  marks the text as data; the thread reads **Sent to agent**.
- **Source:** #2572, #2573, #2574.

## macOS: `.dmg`

### M-1 Install from the disk image

- **Steps:** open `poimen_<version>_<arch>.dmg`, drag poimen to Applications, eject the image, start
  poimen from Applications.
- **Expected:** the app starts. On a signed release Gatekeeper shows at most its first-open prompt ("downloaded from the internet"), never an unidentified-developer warning; `spctl --assess --type execute -vv` says `Notarized Developer ID` ([releasing.md](releasing.md)). An rc/beta without Apple secrets is unsigned and warns. The status bar shows
  the poimen backend and its server version.
- **Source:** #46 (packaging and updater).

### M-2 Server starts detached

- **Steps:** start poimen. Run `pgrep -fl poimen-server`.
- **Expected:** one `poimen-server` runs. Its parent is not poimen (`ps -o ppid= -p <pid>` shows
  launchd, PID 1).
- **Source:** #153, #416.

### M-3 Server survives closing the app

- **Steps:** open a terminal in a space and type a marker line. Quit poimen with Cmd+Q. Run
  `pgrep -fl poimen-server`. Start poimen again.
- **Expected:** the server is still running with the same PID. The terminal is still there with the
  marker line.
- **Source:** #153.

### M-4 Hooks offer and install

- **Steps:** with no poimen hooks in `~/.claude/settings.json` or `~/.copilot/hooks`, start poimen.
  Accept the offer. Run `grep -c poimen-agent-hook ~/.claude/settings.json`. Choose **Not now**,
  restart poimen.
- **Expected:** the offer appears. After install both files hold poimen hook entries. After **Not
  now** the offer returns on the next start while the hooks are missing.
- **Source:** #173, #427.

### M-5 Agent status idle, working, blocked, done

- **Steps:** in a space start Claude Code. Send a prompt. Ask for a step that needs permission. Answer
  it. Let the agent finish. Look at the tab and the sidebar row each time, and view the tab only at
  the end.
- **Expected:** working while it runs, blocked when it waits for permission (tab and row ring),
  working again after the answer, done when it finishes. The row counts the unread done state until
  the tab is viewed.
- **Source:** #154, #286.

### M-6 Start an agent with a prompt

- **Steps:** from poimen start Claude Code in a space with a prompt text.
- **Expected:** the agent starts in a new pane and receives the prompt. Its status changes as in M-5.
- **Source:** #156.

### M-7 Task start and cleanup

- **Steps:** start a task for an issue of a repository with a task mode. When the branch is merged,
  clean up the task.
- **Expected:** the worktree and a new space exist after the start. After cleanup the worktree is
  gone and the space is closed.
- **Source:** #191, #192.

### M-8 Update to the next version

- **Steps:** run the previous version with a running agent and a text in its prompt bar (it holds
  the automatic restart of M-8a). Click **Check for updates**, then
  **Install and restart**. In the new version, read the notice "poimen-server <old> is running,
  <new> is installed": first **Later** (the old server and its terminals stay), then open the
  notice again after a restart of poimen, **Restart server** and read the confirmation.
- **Expected:** the update details say the terminals end when the server is restarted. poimen
  restarts into the new version. The terminals and the agent still run until **Restart server** is
  confirmed; the confirmation names the running terminals that end. After it the bundled server
  runs and the notice is gone. The hooks report status again. Copies of other server versions are
  removed once they stop. The palette entry **Quit poimen and stop server** asks the same
  confirmation, stops the server and quits. With poimen pinned in the Dock, the Dock shows one
  poimen icon after the update (the pinned one, marked as running), never a second one.
- **Source:** #46, #866, `docs/updater.md`.

### M-8a Automatic restart of an outdated server

- **Steps:** run the previous version with two terminals (a shell and an agent) started on that
  version, so both run in a host. Close every other poimen client (TUI, `poimen mcp` waits) and
  leave every prompt bar empty. Install the next version and start it.
- **Expected:** no notice and no confirmation: a toast says "poimen restarted poimen-server <old>
  as <new>; every terminal kept running". Both terminals attach again with their output and input
  control as before. Repeat with a text in a prompt bar (or a running `wait_agent`, or an active
  write grant): the notice "poimen-server <old> is running, <new> is installed" shows and nothing
  restarts until **Restart server** is confirmed. A machine over SSH with an older server is never
  restarted by itself.
- **Source:** #1293, `docs/updater.md`.

### M-8b A crashed server is started again

- **Steps:** with poimen open and a terminal running, end the server process by hand
  (`pkill -9 -x poimen-server`; Windows: Task Manager). Then end it again within ten minutes. Click
  **Retry**.
  Last, stop it with `server.shutdown` of another client, or with **Quit poimen and stop server**.
- **Expected:** after the first end the server runs again within some seconds, the terminal
  attaches again, and the notification center says that the server ended unexpectedly and names
  `server.log`. After the second end nothing starts: the sidebar shows the reason and **Retry**,
  which starts it. A wanted stop starts nothing.
- **Source:** #2516, ADR 0009.

### M-9 App Translocation of a moved app

- **Steps:** run poimen from `~/Downloads` (or from the mounted image) without moving it to
  Applications. Run `ps -o args= -C poimen-server` and `grep poimen-server ~/.claude/settings.json`.
  Quit and start again from the same place.
- **Expected:** the server and the hook commands do not point into a translocated path
  (`/private/var/folders/.../AppTranslocation/`), or poimen asks to be moved to Applications. Record
  which one happens. A translocated path that breaks after a restart is a bug.
- **Source:** #432 (no issue yet; file a bug on failure).

### M-10 CLI inside the bundle and link

- **Steps:** run `/Applications/poimen.app/Contents/MacOS/poimen --version`. Then run
  `sudo ln -sf /Applications/poimen.app/Contents/MacOS/poimen /usr/local/bin/poimen` and, in a new terminal, `poimen --version`.
- **Expected:** both print the version of the app. After the link `poimen` resolves from the PATH.
- **Source:** #519.

### M-11 Update keeps running agents (PTY host)

- **Steps:** run a version that already ships `poimen-pty-host` (not the first one that does: that update
  ends the terminals once, see `docs/updater.md`) with a running agent. Check
  `ls Contents/MacOS` of the app: `poimen-pty-host` sits next to `poimen-server`. Update to the next
  version and restart (confirm **Restart server** if offered).
- **Expected:** the agent and its terminal still run and attach again; `pgrep -fl poimen-pty-host` shows the
  host started before the update. macOS runs the installed binary (no copy under a staging root).
- **Source:** #605, ADR 0009.

### M-12 Homebrew cask

- **Steps:** with no poimen in Applications, run `brew install --cask gravionlabs/tap/poimen`, start poimen and, in a new
  terminal, `which poimen` and `poimen --version`. Open a terminal in a space, then run `brew upgrade` and
  `brew uninstall --cask poimen`; run `pgrep -fl poimen-server`.
- **Expected:** the cask installs the latest stable release; the app starts without an unidentified-developer warning;
  `poimen` resolves to the link of brew (`$(brew --prefix)/bin/poimen`) and prints the app's version. `brew upgrade`
  leaves poimen alone (`auto_updates`). After the uninstall the app and the link are gone, and the server and its
  terminals still run.
- **Source:** #1025.

### M-13 `poimen://` link with the app running

- **Steps:** with poimen in Applications and running, minimize its window. In the browser open
  `poimen://task?repo=<owner/name>&issue=<n>` of a repository with a clone and allow the browser to open poimen.
  Choose **Cancel**. Then open `poimen://task`.
- **Expected:** the window comes to the front with the dialog **Open this item?** of that issue; no second window
  and no second Dock icon appear, and nothing starts. The second link shows only the notice "Link not opened: the
  link has no repo".
- **Source:** #2469.

### M-14 `poimen://` link with the app closed

- **Steps:** quit poimen, then open the first link of M-13 in the browser. Choose **Cancel**.
- **Expected:** poimen starts and shows the dialog of the issue once.
- **Source:** #2469.

### M-15 System notification for a blocked agent

- **Steps:** in Settings > Backend > Notifications click **Send test** and open the Notification Center. Start Claude Code in a
  space, ask for a step that needs permission and bring another app to the front before it asks. Click the
  notification. Repeat with the poimen window in front. Set `"notifications": { "enabled": false }` in `config.json`
  and repeat with another app in front.
- **Expected:** the test notification arrives under the name and icon of poimen. With another app in front one notification
  "Claude Code is waiting for you" with the space and the terminal appears per block, without the text of the
  question. None appears with poimen in front, and none with `enabled` off. Note what the click did.
- **Source:** #2555.

### M-16 Several hundred notifications leave the window responsive

- **Steps:** with another app in front, run in a poimen terminal
  `for i in $(seq 300); do poimen-server report agent --state blocked --source test --agent test; sleep 1; poimen-server report agent --state working --source test --agent test; sleep 1; done`.
  During and after the loop switch to poimen, type in a terminal and switch tabs. Note the thread count of the app in
  Activity Monitor before and after, and run `sample` on the app for 5 seconds after the loop.
- **Expected:** about 300 notifications arrive, the window keeps updating and input has no delay, the thread count is the
  one from before (a few more or less), and the sample shows no `NSTimer` and no `deliveredNotifications` on the
  main thread.
- **Source:** #2555, #676.

### M-17 A failed verify goes back to the agent

- **Steps:** in a repository whose trusted project file has `"verifyPolicy": "return"` and a `verify` that fails once
  (`test -e .verified || { touch .verified; echo "run it again"; exit 1; }`), let poimen start Claude Code with a small
  task and wait for its report. Do not type into its terminal.
- **Expected:** the agent gets the line that starts `poimen: the verify command of this project failed`, fixes the cause
  and reports again, and the second verify passes.
- **Source:** #2601.

### M-18 Watch pull request

- **Steps:** in a space with an idle Claude Code agent and an open pull request whose checks failed, open the Checks view
  of the space panel and switch **Watch pull request** on.
- **Expected:** within 6 minutes the mark on the space card and on the tab, one prompt that starts with
  `Pull request watch:` and names the repository and the number, and no second prompt for the same commit.
- **Steps (review comment):** with a second account that is a collaborator of the repository, comment on a line of
  the pull request. Then answer it with your own account.
- **Expected:** within 6 minutes one prompt that says the pull request has new review comments and holds no text of the
  comment; your answer causes none.
- **Steps (conflict):** push a commit to the base branch that conflicts with the branch of the pull request.
- **Expected:** within 6 minutes of GitHub showing the conflict, one prompt that says the pull request conflicts with its
  base branch.
- **Source:** #2583, #2585.

## Windows: `-setup.exe`

The open M10 checks (W-S-9 to W-S-14) run once, here. The `.msi` section repeats the core flows.

### W-S-1 Install

- **Steps:** run `poimen_<version>_x64-setup.exe`, accept the defaults, start poimen from the Start
  menu.
- **Expected:** the installer finishes without error. poimen starts. The status bar shows the backend
  and its server version.
- **Source:** #417, #416.

### W-S-2 Server starts without a console window

- **Steps:** start poimen. Open Task Manager and look for `poimen-server.exe`.
- **Expected:** the process runs from `%LOCALAPPDATA%\poimen-server\bin\<version>\` (the staged
  copy) and no console window appears.
- **Source:** #416, #417.

### W-S-3 Server survives closing the app

- **Steps:** open a PowerShell terminal in a space and type a marker line. Close poimen. Check Task
  Manager. Start poimen again.
- **Expected:** `poimen-server.exe` still runs with the same PID. The terminal is intact.
- **Source:** #416, #417.

### W-S-4 Hooks offer and install (Claude Code and Copilot CLI)

- **Steps:** with no poimen hooks, start poimen and accept the offer. Check
  `%USERPROFILE%\.claude\settings.json` and `%USERPROFILE%\.copilot\hooks`. Choose **Not now**, restart
  poimen.
- **Expected:** both files hold poimen hook entries after install. The offer returns after **Not now**
  while the hooks are missing.
- **Source:** #173, #416, #427.

### W-S-5 Agent status idle, working, blocked, done

- **Steps:** in one space start Claude Code and in another GitHub Copilot CLI, both in PowerShell.
  Run M-5 in each.
- **Expected:** both report status as in M-5, in the sidebar and the Output and Flow panels. Agent
  icons match the agent.
- **Source:** #154, #155, #417.

### W-S-6 Start an agent with a prompt

- **Steps:** from poimen start Claude Code with a prompt, in a `cmd.exe` terminal and in PowerShell.
- **Expected:** the agent starts in both shells and receives the prompt.
- **Source:** #156, #417.

### W-S-7 Task start and cleanup

- **Steps:** start a task for an issue in a repository with a task mode, then clean it up after the
  merge.
- **Expected:** the worktree and space exist after the start. After cleanup the worktree is removed.
  If an agent in the task still runs, cleanup says so and does not remove the worktree.
- **Source:** #191, #192.

### W-S-8 Update to the next version

- **Steps:** run the previous version with a running agent and a PowerShell terminal, and a text
  in the agent's prompt bar (it holds the automatic restart, M-8a). Check for updates, then install
  and restart.
- **Expected:** the update installs although `poimen-server.exe` of the old version runs. The
  terminals survive until the notice "poimen-server <old> is running, <new> is installed" is
  answered with **Restart server** (the confirmation names the terminals that end); **Later**
  keeps the old server. The new version starts its own copy only when no server answers. No second
  server starts against the taken pipe.
- **Source:** #46, `docs/updater.md`.

### W-S-9 Breakaway denied inside a job

- **Steps:** start poimen from a parent process that puts it in a job object which forbids breakaway
  (record the launcher used). Start the server through poimen.
- **Expected:** poimen starts the server or shows a clear error. It never hangs, and it does not leave
  the backend unset without a message. Record the exact text.
- **Source:** #416 (open check, PR #422).

### W-S-10 Elevated-server denial text

- **Steps:** start `poimen-server.exe` as administrator. Start poimen without elevation and try to
  connect.
- **Expected:** the connection is refused with the clear message from the plan of #412 and #416
  (a text that says the server runs elevated and poimen must be started the same way). Record the
  exact text.
- **Source:** #416 (open check, PR #422).

### W-S-11 Rename over a running staged copy

- **Steps:** keep the staged copy of the current version running. Run the setup of the next version.
- **Expected:** the installer replaces the installed `poimen-server.exe` without an error about a
  locked file. The running copy keeps serving its terminals. The new version starts its own copy only
  after the old server stops.
- **Source:** #416 (open check, PR #422), `docs/updater.md`.

### W-S-12 Claude Code honors `"shell": "powershell"`

- **Steps:** open `%USERPROFILE%\.claude\settings.json` and find the poimen hook entries. Check the
  `shell` key of each. Run a prompt in Claude Code and watch the status.
- **Expected:** each entry sets `"shell": "powershell"`. Claude Code runs the hook and the status
  changes in poimen. If the status does not change, the hook did not run; record the Claude Code
  version.
- **Source:** #416 (open check, PR #422).

### W-S-13 Copilot CLI loads the hooks on Windows

- **Steps:** check that `%USERPROFILE%\.copilot\hooks` holds the poimen hook. Open three spaces from
  a layout (panes `agent`, `tests`, `shell`), start Copilot CLI in the `agent` pane of each, run a
  prompt in each and watch the status. Repeat with Claude Code.
- **Expected:** Copilot CLI loads the hook and the status changes in poimen, in every space.
  `%LOCALAPPDATA%\poimen-server\hooks.log` has no new line; if it has one, its reason goes into
  the issue.
- **Source:** #416 (open check, PR #422), #155, #485.

### W-S-14 ConPTY cursor and IME

- **Steps:** in PowerShell run `Write-Host "abc"` and move the cursor with the arrow keys. Resize the
  window and run a full-screen program (for example `less` on a long file). Compose Japanese text with
  the Microsoft IME in the terminal.
- **Expected:** the cursor sits where the text ends after moves and resizes. The IME composition shows
  at the cursor and commits once, without a duplicate. Known ConPTY limits are listed in
  `src-tauri/vendor/portable-pty/POIMEN.md` and ADR 0009. Record each difference from them.
- **Source:** #416 (open check, PR #422).

### W-S-15 CLI on the user PATH

- **Steps:** after W-S-1 open a new terminal (cmd or PowerShell) and run `poimen --version` and `where poimen`. Uninstall
  poimen, open a new terminal and run `where poimen`.
- **Expected:** `poimen.exe` is found in the install directory and prints the app version. After the uninstall the
  install directory is gone from the user PATH (Settings > Environment Variables) and `where poimen` finds nothing.
- **Source:** #519.

### W-S-16 Update keeps running agents (PTY host)

- **Steps:** as M-11 on Windows: a version with the host, a running agent and a PowerShell terminal. Check
  `%LOCALAPPDATA%\poimen-server\bin\<version>\` for `poimen-server.exe` and `poimen-pty-host.exe`. Install the
  next version and restart poimen.
- **Expected:** the update installs while the host runs, and the terminals and the agent survive. The new
  version has its own directory; the old one stays while its host runs and is removed after the last
  terminal of that version has ended.
- **Source:** #605, ADR 0009.

### W-S-17 `poimen://` link with the app running

- **Steps:** as M-13. Then start poimen a second time from the Start menu while its window is minimized.
- **Expected:** as M-13 (one window, one taskbar entry). The second start brings the running window to the front
  and opens no other one.
- **Source:** #2469.

### W-S-18 `poimen://` link with the app closed

- **Steps:** as M-14.
- **Expected:** as M-14. When this poimen is updated from inside the app afterwards, the dialog does not come back after the
  restart.
- **Source:** #2469.

### W-S-19 System notification for a blocked agent

- **Steps:** as M-15.
- **Expected:** as M-15; the toast carries the name and icon of poimen, not of PowerShell. A click on it while it is on
  screen brings poimen to the front, also when minimized, and opens the tab of the agent; a click on the test
  notification only brings poimen to the front. Once it moved to the notification center of Windows the click is not
  reported.
- **Source:** #2555.

### W-S-20 Several hundred notifications leave the window responsive

- **Steps:** as M-16 with a PowerShell loop and the thread count of Task Manager.
- **Expected:** as M-16.
- **Source:** #2555, #676.

## Windows: `.msi`

The core flows run again on the `.msi` package. The open M10 checks are covered in the `-setup.exe`
section.

### W-M-1 Install

- **Steps:** run `poimen_<version>_x64_en-US.msi` (or `msiexec /i <file>.msi /l*v install.log`).
  Start poimen.
- **Expected:** the install finishes without error. poimen starts with the backend and server
  version in the status bar. The log has no error entries.
- **Source:** #417, #416.

### W-M-2 Server starts without a console window

- **Steps:** as W-S-2.
- **Expected:** as W-S-2.
- **Source:** #416, #417.

### W-M-3 Server survives closing the app

- **Steps:** as W-S-3.
- **Expected:** as W-S-3.
- **Source:** #416, #417.

### W-M-4 Hooks offer and install

- **Steps:** as W-S-4.
- **Expected:** as W-S-4.
- **Source:** #173, #416, #427.

### W-M-5 Agent status and start with a prompt

- **Steps:** as W-S-5 and W-S-6, one agent each.
- **Expected:** as W-S-5 and W-S-6.
- **Source:** #154, #156, #417.

### W-M-6 Task start and cleanup

- **Steps:** as W-S-7.
- **Expected:** as W-S-7.
- **Source:** #191, #192.

### W-M-7 Update to the next version

- **Steps:** as W-S-8, with the next `.msi` (or with the in-app update if it offers the `.msi`).
  Record which package the update installed.
- **Expected:** as W-S-8, including the outdated-server notice, **Restart server** with its
  confirmation and **Later**. The terminals survive until the restart is confirmed.
- **Source:** #46, `docs/updater.md`.

### W-M-8 CLI on the user PATH

- **Steps:** after W-M-1 open a new terminal and run `poimen --version` and `where poimen`. Uninstall the package and
  check again.
- **Expected:** `poimen.exe` is found and prints the app version. The uninstall removes the directory from the user PATH.
- **Source:** #519.

### W-M-9 `poimen://` link with the app running

- **Steps:** as W-S-17.
- **Expected:** as W-S-17.
- **Source:** #2469.

### W-M-10 `poimen://` link with the app closed

- **Steps:** as W-S-18.
- **Expected:** as W-S-18.
- **Source:** #2469.

### W-M-11 System notification for a blocked agent

- **Steps:** as W-S-19.
- **Expected:** as W-S-19, including what a click on the toast does.
- **Source:** #2555.

## Linux: `.deb`

### L-D-1 Install

- **Steps:** run `sudo apt install ./poimen_<version>_amd64.deb`. Run `dpkg -L poimen` and check that
  `poimen-server` is listed. Start poimen from the menu.
- **Expected:** the install finishes. `poimen-server` is installed next to poimen. The status bar shows
  the backend and server version.
- **Source:** #46 (packaging and updater).

### L-D-2 Server starts detached

- **Steps:** start poimen. Run `pgrep -fl poimen-server`.
- **Expected:** one `poimen-server` runs, not a child of poimen (`ps -o ppid= -p <pid>` is not the
  poimen PID).
- **Source:** #153.

### L-D-3 Server survives closing the app

- **Steps:** open a terminal in a space and type a marker line. Quit poimen. Run `pgrep -fl
poimen-server`. Start poimen again.
- **Expected:** the same server PID runs. The terminal is intact.
- **Source:** #153.

### L-D-4 Hooks offer and install

- **Steps:** as M-4. Check `~/.claude/settings.json` and `~/.copilot/hooks`.
- **Expected:** as M-4.
- **Source:** #173, #427.

### L-D-5 Agent status idle, working, blocked, done

- **Steps:** as M-5.
- **Expected:** as M-5.
- **Source:** #154, #155, #286.

### L-D-6 Start an agent with a prompt

- **Steps:** as M-6.
- **Expected:** as M-6.
- **Source:** #156.

### L-D-7 Task start and cleanup

- **Steps:** as M-7.
- **Expected:** as M-7.
- **Source:** #191, #192.

### L-D-8 Update to the next version

- **Steps:** with a text in an agent's prompt bar (it holds the automatic restart, M-8a), install
  the next `.deb` (or use the in-app update, if it offers the package), restart poimen.
- **Expected:** poimen runs the new version and shows "poimen-server <old> is running, <new> is
  installed". The server that still runs keeps the terminals until **Restart server** is confirmed
  (the confirmation names the terminals that end); **Later** keeps it. The hooks report status
  again after the server restarts.
- **Source:** #46, `docs/updater.md`.

### L-D-9 CLI in the app package and as `poimen-cli`

- **Steps:** after L-D-1 run `dpkg -L poimen | grep /usr/bin/poimen$` and `poimen --version`. On a host without the app
  run `sudo apt install ./poimen-cli_<version>_amd64.deb`, `dpkg -L poimen-cli`, `poimen --version` and `poimen-server --version`, start `poimen-server` and run `poimen doctor`. Try to install
  `poimen-cli` next to the app.
- **Expected:** `/usr/bin/poimen` comes with the app package and with `poimen-cli` alone; both print the version. `poimen-cli` also installs `/usr/bin/poimen-server` and
  `/usr/bin/poimen-pty-host`, and `poimen doctor` finds the server. The two
  packages conflict, so apt refuses to install both.
- **Source:** #519, #1177.

### L-D-10 `poimen://` link with the app running

- **Steps:** run `xdg-mime query default x-scheme-handler/poimen`. Then as M-13. Then start poimen a second time from
  the menu while its window is minimized.
- **Expected:** the query names the desktop file of the package. As M-13. The second start opens no other window and
  brings the running one to the front (a Wayland desktop may only mark it as asking for attention; record which).
- **Source:** #2469.

### L-D-11 `poimen://` link with the app closed

- **Steps:** as M-14.
- **Expected:** as M-14.
- **Source:** #2469.

### L-D-12 System notification for a blocked agent

- **Steps:** as M-15 on GNOME.
- **Expected:** as M-15, and the notification stays until it times out or is dismissed (it does not vanish at once). Note
  the desktop.
- **Source:** #2555.

### L-D-13 Several hundred notifications leave the window responsive

- **Steps:** as M-16 with the thread count from `/proc/<pid>/task`.
- **Expected:** as M-16.
- **Source:** #2555, #676.

## Linux: `.rpm`

Run this section on the stable release once it is published.

### L-R-1 Install

- **Steps:** run `sudo dnf install ./poimen-<version>.x86_64.rpm` (or `sudo rpm -i`). Run
  `rpm -ql poimen` and check that `poimen-server` is listed. Start poimen.
- **Expected:** the install finishes. `poimen-server` is installed next to poimen. The status bar shows
  the backend and server version.
- **Source:** #46 (packaging and updater).

### L-R-2 Server starts detached

- **Steps:** as L-D-2.
- **Expected:** as L-D-2.
- **Source:** #153.

### L-R-3 Server survives closing the app

- **Steps:** as L-D-3.
- **Expected:** as L-D-3.
- **Source:** #153.

### L-R-4 Hooks offer and install

- **Steps:** as M-4.
- **Expected:** as M-4.
- **Source:** #173, #427.

### L-R-5 Agent status idle, working, blocked, done

- **Steps:** as M-5.
- **Expected:** as M-5.
- **Source:** #154, #155, #286.

### L-R-6 Start an agent with a prompt

- **Steps:** as M-6.
- **Expected:** as M-6.
- **Source:** #156.

### L-R-7 Task start and cleanup

- **Steps:** as M-7.
- **Expected:** as M-7.
- **Source:** #191, #192.

### L-R-8 Update to the next version

- **Steps:** as L-D-8, with the next `.rpm`.
- **Expected:** as L-D-8, including the notice, **Restart server** with its confirmation and
  **Later**.
- **Source:** #46, `docs/updater.md`.

### L-R-9 CLI in the app package and as `poimen-cli`

- **Steps:** after L-R-1 run `rpm -ql poimen | grep /usr/bin/poimen$` and `poimen --version`. On a host without the app
  run `sudo dnf install ./poimen-cli-<version>-1.x86_64.rpm`, `rpm -ql poimen-cli`, `poimen --version` and `poimen-server --version`, start `poimen-server` and run `poimen doctor`.
- **Expected:** `/usr/bin/poimen` comes with the app package and with `poimen-cli` alone; both print the version.
  `poimen-cli` also installs `/usr/bin/poimen-server` and `/usr/bin/poimen-pty-host`.
- **Source:** #519, #1177.

### L-R-10 `poimen://` link with the app running

- **Steps:** as L-D-10.
- **Expected:** as L-D-10.
- **Source:** #2469.

### L-R-11 `poimen://` link with the app closed

- **Steps:** as L-D-11.
- **Expected:** as L-D-11.
- **Source:** #2469.

### L-R-12 System notification for a blocked agent

- **Steps:** as L-D-12.
- **Expected:** as L-D-12.
- **Source:** #2555.

## Linux: `.AppImage`

The AppImage runs its program from a temporary FUSE mount (`/tmp/.mount_poimen…`) that is gone after
the app exits. The server is therefore staged into a stable per-version copy (#423, PR #424). The
checks A-7 to A-9 verify that staging.

### A-1 Install (run the file)

- **Steps:** make `poimen_<version>_amd64.AppImage` executable and run it. Quit it.
- **Expected:** poimen starts from the file without FUSE errors (or the error text names the missing
  FUSE package, which is recorded as a gap for the install instructions). The status bar shows the
  backend and server version.
- **Source:** #423.

### A-2 Server starts detached

- **Steps:** start poimen. Run `ps -o args= -C poimen-server`.
- **Expected:** one `poimen-server` runs from `$XDG_DATA_HOME/poimen-server/bin/<version>/poimen-server`
  (default `~/.local/share/...`), not from `/tmp/.mount_…`.
- **Source:** #423, #153.

### A-3 Server survives closing the app

- **Steps:** open a terminal in a space and type a marker line. Quit poimen. Run
  `ls -d /tmp/.mount_poimen*` and `pgrep -fl poimen-server`. Start the AppImage again.
- **Expected:** the mount is gone after quit, the server with the same PID still runs, and the terminal
  is intact.
- **Source:** #153, #423.

### A-4 Hooks offer and install

- **Steps:** with no poimen hooks, start the AppImage and accept the offer. Check
  `~/.claude/settings.json` and `~/.copilot/hooks`.
- **Expected:** the hook commands point at the stable path (the staged copy or its stable link), not at
  `/tmp/.mount_…`. The offer does not return after install.
- **Source:** #173, #423, #429.

### A-5 Agent status idle, working, blocked, done

- **Steps:** as M-5.
- **Expected:** as M-5.
- **Source:** #154, #155, #286.

### A-6 Start an agent with a prompt

- **Steps:** as M-6.
- **Expected:** as M-6.
- **Source:** #156.

### A-7 AppImage passes `APPIMAGE` and `APPDIR`

- **Steps:** start the AppImage. Find the PID of the poimen process (`pgrep -f poimen` for the
  process started from the AppImage, not the server) and run
  `tr '\0' '\n' < /proc/<pid>/environ | grep -E '^(APPIMAGE|APPDIR)='`.
- **Expected:** both variables are set. `APPDIR` is the mount path, `APPIMAGE` is the file path. The
  staging code reads them to decide to copy the server.
- **Source:** #423 (open check, PR #424).

### A-8 Staged server outlives the mount

- **Steps:** as A-3, and then check the staged file with `ls -l` on the path from A-2.
- **Expected:** the staged file exists after the mount is gone, and the server that runs from it keeps
  serving the terminals. Record the path.
- **Source:** #423 (open check, PR #424).

### A-9 Hooks after a restart

- **Steps:** quit the AppImage, start it again (the mount path changes). Run a prompt in Claude Code and
  in Copilot CLI and watch the status.
- **Expected:** the hook commands still point at the stable path. The status updates without a new
  hook install.
- **Source:** #423 (open check, PR #424), #429.

### A-10 Hooks and server after an update

- **Steps:** keep the previous AppImage with a running agent. Run the next AppImage version (a second
  file) and quit the first. Run a prompt in Claude Code.
- **Expected:** the new version stages its own copy under its version directory, and the hooks follow
  the stable link so the status works. The old copy is removed only after its server stops. Record any
  ENOENT error, which is a known gap of PR #424 when two versions run at once.
- **Source:** #423 (open check, PR #424), #46, `docs/updater.md`.

### A-11 Task start and cleanup

- **Steps:** as M-7.
- **Expected:** as M-7.
- **Source:** #191, #192.

### A-12 Update to the next version

- **Steps:** as M-8 with the next AppImage.
- **Expected:** as M-8. The hooks still work (A-9).
- **Source:** #46, #423.

### A-13 CLI path in the AppImage

- **Steps:** run `./poimen_<version>_amd64.AppImage --appimage-extract`, then `squashfs-root/usr/bin/poimen --version`.
- **Expected:** the extracted `squashfs-root/usr/bin/poimen` prints the app version. The installation guide ("Console") names this path.
- **Source:** #519.

### A-14 Update keeps running agents (PTY host)

- **Steps:** as A-10 with a version that ships the host: a running agent, then run the next AppImage and
  quit the first. Check `$XDG_DATA_HOME/poimen-server/bin/<version>/` for `poimen-server` and
  `poimen-pty-host`.
- **Expected:** the terminals and the agent survive. The old version's directory stays while its host or
  server runs and is removed afterwards. The `.deb` and `.rpm` run the installed host (L-D-8, L-R-8 plus
  `pgrep -fl poimen-pty-host`).
- **Source:** #605, ADR 0009.

### A-15 No `poimen://` handler

- **Steps:** on a system without another poimen package, run the AppImage, then `xdg-mime query default x-scheme-handler/poimen`.
- **Expected:** the query prints nothing: the AppImage does not register the scheme. **Open Item from Link…** still takes the link.
- **Source:** #2469.

### A-16 System notification for a blocked agent

- **Steps:** as L-D-12.
- **Expected:** as L-D-12.
- **Source:** #2555.

## Azure DevOps (a real organization)

The tests of the Azure DevOps paths use a fake `az`.
These items need a repository whose `origin` is Azure DevOps, the Azure CLI with the `azure-devops` extension and `az login`.
They do not depend on the package: run them once per release with `pnpm tauri dev`.

### AZ-1 Start a task from a work item

**Steps:** in a space of the repository run **Start task from issue…**, pick a work item of the current iteration; then start a second task by typing the id of a work item that is not listed.

**Expected:** the picker lists the open work items of the current iteration of the default team; each start creates a worktree, a branch and a space with the agent; the prompt names the id, the title and the address of the work item and says that its text is data; the space links the work item.

**Source:** #2554

### AZ-2 Check out a pull request

- **Steps:** on the Pull requests page click **Check out** on an active pull request of the repository; close the space
  and click **Open space** on the same row.
- **Expected:** a worktree on the source branch exists and tracks `origin`; the space opens on it both times; nothing
  changed on Azure DevOps.
- **Source:** #2554.

### AZ-3 Clean up after a completed pull request

- **Steps:** complete the pull request of a task worktree on Azure DevOps with a squash merge and with the source branch
  deleted; keep one worktree with an active pull request and one with uncommitted changes; run
  `git fetch --prune origin` in the repository, wait 30 seconds and run **Clean up merged tasks**.
- **Expected:** only the worktree of the completed pull request is removed, with its local branch, and its space is
  closed; the other two stay and the notice counts them.
- **Source:** #2554

### AZ-4 Agent action on a pull request

- **Steps:** open `⋯` on a pull request row and run **Review**; run it again with Shift and "Diff only"; create a
  conflict with the target branch and open the menu again.
- **Expected:** the agent starts with the number, title, address and branches of the pull request; the prompt has no `gh`
  command and says that the text is data; the row shows the badge while the agent runs and loses it afterwards;
  **Resolve conflicts** is offered only for the conflicting pull request and **Fix checks** is disabled with its reason.
- **Source:** #2554

### AZ-5 Start task and agent action on a work item

- **Steps:** on the Issues page open `⋯` on a work item of type Feature without children and choose **Start task…**; on
  another one choose **Plan**.
- **Expected:** the task picker opens with the item preselected; **Plan** starts an agent whose prompt names the work
  item and its address and says that the text is data; the row shows the badge while the agent runs.
- **Source:** #2554

### AZ-6 Work item link in a terminal

- **Steps:** in a terminal of a space of the repository print the address of a work item of its project
  (`echo <address>`) and Cmd/Ctrl+click it; do the same with a work item of another project.
- **Expected:** the first click opens the task picker with the id preselected; the second opens the browser.
- **Source:** #2554

## CLI archives (all platforms)

### C-1 Standalone archive

- **Steps:** download `poimen-<version>-<target>.tar.gz` (Linux musl, macOS) or `.zip` (Windows) from the release, check
  it against `SHA256SUMS`, extract it and run `poimen --version`.
- **Expected:** the archive holds only `poimen` (`poimen.exe`), which runs without the app installed.
- **Source:** #519.
