# ADR 0032: Browser pane for agents

- Status: Proposed; Not built, Feature #1352
- Date: 2026-12-06
- Issues: #1353, Feature #1352; amends [ADR 0007](0007-plugin-system-with-sandboxed-worker-and-view-contexts.md) only by a cross-reference (#957 gets a note)
- Builds on: [ADR 0007](0007-plugin-system-with-sandboxed-worker-and-view-contexts.md) (authority levels, level 5+ reserved for native parts), [ADR 0012](0012-mcp-server-for-agent-sessions.md) (MCP server for agent sessions), [ADR 0009](0009-terminal-ownership-in-a-stable-pty-host-server-updates-without-losing-terminals.md) (processes that outlive the app)

## Context

poimen opens links in the system browser. There is no browser inside the app, so an agent that works on a web page (a local dev server, a documentation site, a pull request preview) cannot see the page, and the user cannot point at an element and hand it to the agent.

The owner decided on 2026-11-26 for a browser pane with element pick and agent tools, and prefers to drive the user's installed Chrome or Chromium over the Chrome DevTools Protocol (CDP). This ADR compares that option with two others, works out the preferred one, and answers whether a plugin may supply the browser package.

Prior art: [Orca](https://github.com/stablyai/orca) (compared on 2026-11-26 at commit 4ffd36557ba) ships a browser pane with element grab and an agent browser; its `src/main/browser/*`, `browser/element-grab` and `components/browser-pane` were the reference for the questions below.

## Options compared

| Option | Browser engine | Pane | Agent tools | Cost |
|---|---|---|---|---|
| A. CDP to the installed browser (preferred) | the user's Chrome, Chromium, Edge or Brave, with poimen's own profile | frames from `Page.startScreencast`, input through `Input.dispatch*` | CDP commands behind the MCP tools | no bundled engine; depends on a browser the user has |
| B. Tauri multi-webview | the system webview (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux) | a child webview placed over the app | CDP only where the engine offers it (WebView2 yes, WKWebView and WebKitGTK no) | no download; the feature differs per OS and cannot drive the agent tools on macOS and Linux |
| C. Bundled Chromium (Chrome for Testing), downloaded on demand | a pinned Chrome for Testing build | as A | as A | a large download per install, a signing and update path to keep, and a second browser beside the user's |

Option A is the only one that gives the same agent tools on all three systems without a second engine. Option B is rejected for the missing CDP on two of three systems. Option C stays as the fallback of A (see below), not as the default.

## Decision

Option A. poimen starts a Chromium-family browser with its own profile directory and `--remote-debugging-pipe`, so no port is opened. The pane shows the page from the screencast, sends the user's mouse and keyboard back through `Input.dispatch*`, picks elements through the `DOM` and `Overlay` domains, and the MCP tools of ADR 0012 map onto CDP commands.

### Finding a browser

- Windows: the registry keys `App Paths` for `chrome.exe`, `msedge.exe` and `brave.exe`, then the default install directories under `%ProgramFiles%`, `%ProgramFiles(x86)%` and `%LocalAppData%`.
- macOS: the application bundles under `/Applications` and `~/Applications` (Google Chrome, Chromium, Microsoft Edge, Brave Browser), with the executable taken from the bundle's `Info.plist`.
- Linux: `google-chrome`, `google-chrome-stable`, `chromium`, `chromium-browser`, `microsoft-edge`, `brave-browser` on `PATH`, then the desktop entries under `/usr/share/applications`. A Flatpak or Snap install is not found in version 1; the hint names the path setting instead.
- The user may set the executable in the settings. A setting wins over the search.
- No browser found: the pane shows a hint with the install links and the setting. The bundled fallback of option C is offered only when the user asks for it in the settings; it is not downloaded silently.
- The browser version must support `--remote-debugging-pipe` and the domains above. poimen reads the version from `Browser.getVersion` and refuses an older one with the minimum version in the hint.

### Transport

- Pipe, not port: the browser reads CDP messages from fd 3 and writes to fd 4 (on Windows, the pipe equivalents). Nothing listens on a port, so another local process cannot attach to the browser. This is the security reason; the speed is the same.
- One pipe per browser process. poimen owns the process, not the user's browser: it runs with `--user-data-dir` set to poimen's profile, so an already running user browser does not take the command over.

### Screencast, latency and input

- `Page.startScreencast` sends JPEG frames. poimen acknowledges each frame with `Page.screencastFrameAck` and asks for a new one only after the pane has drawn the last one, so a slow pane slows the frames and never builds a queue.
- The frame rate is a setting with a cap of 30 frames per second; the default is 15, which keeps the pane light and is enough to read a page. Latency is the time from the browser's frame to the pane, and it is measured in the pane, not guessed.
- Input: mouse, wheel and keyboard events go through `Input.dispatchMouseEvent` and `Input.dispatchKeyEvent`. The pane maps its own coordinates back to the page size, so a scaled pane clicks the right place.
- IME: composition goes through `Input.insertText` after the composition ends. Full in-progress composition in the page is a known gap of version 1; the pane says so in its help.
- Clipboard: copy and paste use the app's clipboard through a host command, not the page's clipboard permission, so the page cannot read the user's clipboard.

### Files, downloads and pages

- Uploads: `DOM.setFileInputFiles` on a file the user picks in the app. Only a file chosen by the user is sent, never a path an agent names alone.
- Downloads: `Browser.setDownloadBehavior` with a directory in poimen's profile, `deny` for anything else. A download is shown in the pane and only moved into a space when the user says so.
- Several pages: one target per tab of the pane. Each worktree gets its own browser profile and its own pages, so two worktrees do not see each other's sessions. Closing a tab closes its target; closing the pane keeps the browser running for the reopen, and an idle browser stops after a set time, as an idle agent does under ADR 0014.
- Closing the user's browser (the one found on the system) does not apply: poimen only closes the process it started. If the user closes poimen's window, the process ends with poimen's own session; a browser that was started by poimen and is still running after a poimen restart is found by its pipe file and reattached only when its profile matches.
- Updating the browser: poimen detects a version change on the next start and refuses to attach to a browser older than the minimum. A running browser keeps its version until it is closed; poimen does not update it.

### Plugin or built-in

The pane, element pick and the MCP tools are built-in (tier 1 of ADR 0007). They stay in the app because they touch the agents' tools and the consent of ADR 0012.

A plugin can supply the browser package only through the native companion authority level that ADR 0007 reserves as level 5+. Such a companion would run a native process that poimen starts and stops, so the level needs what level 5 must define:

- a pinned version and a checksum for the package, verified before the first start;
- consent shown for the native code, separate from the consent for views and workers;
- started and stopped by the host, with the command as an argument list, never a shell string;
- no access to the user's profile of the browser it does not own.

Until that level exists, the browser is not a plugin. The amendment that adds level 5 names this ADR as its first user, and this ADR names it back.

### Agent tools

The MCP server of ADR 0012 gets these tools. Each maps onto CDP commands and returns the page state from poimen's own record, not from the page.

| Tool | Maps to | Consent |
|---|---|---|
| `browser_navigate` | `Page.navigate` | the caller's own space: none; another space: confirmation, as for writes of ADR 0012 |
| `browser_snapshot` | `Accessibility.getFullAXTree` (reduced) | none (read) |
| `browser_click` | `Input.dispatchMouseEvent` on a node from the last snapshot | as navigate |
| `browser_fill` | `DOM.focus` and `Input.insertText` | as navigate |
| `browser_eval` | `Runtime.evaluate` in the page | confirmation every time, shown with the expression |
| `browser_screenshot` | `Page.captureScreenshot` | none (read); the image goes to the caller only |

An agent cannot ask for a page in another worktree's profile. Element pick is a user action: the user picks an element, and the pane sends its snapshot reference to the agent that the user chooses.

## Security rules

- The browser runs with poimen's own profile directory, never the user's default profile, so no cookie store, password store or extension of the user is read.
- poimen does not read or write the cookies of any profile except the one it started, and never passes them to an agent.
- Local URLs (`localhost`, loopback, private ranges) are allowed only when the user opens them; an agent navigates to them only in the caller's own space.
- Hosts are allowed by a list the user keeps in the settings. A host not on the list needs the user's confirmation for each navigation of an agent.
- `browser_eval` never runs without a confirmation, and its expression is shown in full.
- The pipe is local to the user's account; no open port exists.

## Alternatives considered

- Option B and option C as above.
- A plugin-provided browser at level 3 or 4: rejected, since a browser is native code and level 3 and 4 run only JavaScript in a webview sandbox.
- Driving the browser through Playwright: rejected, since it adds a second protocol client and a bundled driver version to keep in step with the browser.

## Consequences

- The pane and the agent tools are built in. poimen gains a screencast loop, a process owner for the browser and a CDP client.
- Surviving a server update is not required in version 1; the browser stops with the server unless a later ADR adds a stable owner as ADR 0009 does for terminals.
- Agents can read and drive a page only with the consent above; the user gets element pick.
- Without a browser on the machine the feature shows a hint, not a download.
- The browser package as a plugin waits for the native companion level of ADR 0007.
- Implementation is out of scope of this ADR and goes to its own issues.
