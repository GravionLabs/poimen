# Changelog

All notable changes to GravionLabs/poimen are documented here.
Versioning follows [Semantic Versioning](https://semver.org/).

---

## [0.90.0] — 2027-01-01

### Bug Fixes
- **github**: Compile and test with the non-major dependency updates (#2763)
- **a11y**: Clear the accessibility baseline outside the sidebar (#2764)
- **terminal**: Text cannot be selected on macOS while the program in the pane uses the mouse (#2807)
- **ui**: Outlined gray buttons show the border of Helix (#2812)
- **terminal**: Text a program copies with OSC 52 reaches the clipboard (#2808)


### Documentation
- **phone**: The TestFlight secrets live in the signing environment (#2801)
- **phone**: Keep the place of the signing values out of the docs (#2804)
- Cut the agent notes to what nothing else shows (#2814)
- **agents**: The notes are removed, AGENTS.md holds only what code and checks do not (#2819)


### Features
- **flow**: The Flow tab shows kinds and states as the demo of Helix does (#2761)
- **integration**: Register poimen mcp for Gemini CLI (#2762)
- **phone**: A pairing can be cancelled, and the retry time counts down (#2765)
- **integration**: Register poimen mcp for Codex CLI (#2794)
- **integration**: Register poimen mcp for opencode (#2797)
- **phone**: Mobile shell and grouped lists of Helix in the phone app (#2823)
- The app shows its release notes (#2826)


### Refactoring
- **ui**: Core imports no feature in a circle, and a check keeps the direction (#2785)
- **app**: The backend trait is split and has no refusing defaults (#2783)
- **server**: The rules of terminal tokens are decided without a server (#2786)
- **server**: The rules of hibernation are decided without a server (#2787)
- **app**: Settings code gets the home directory as an argument (#2788)
- **ui**: What runs at the start lives in services, not in the root component (#2789)
- **server**: The server gets its dependencies when it is created (#2791)
- **core**: The trust in a repository depends on no guess about the running program (#2790)
- **palette**: The app and the console rank with the fuzzy matching of Helix (#2793)


## [0.89.0] — 2026-12-27

### Bug Fixes
- **worktree**: Take the fetched commit from a ref of its own, not from FETCH_HEAD (#2706)
- **server**: Mark the gap of a failed history write and do not reread the log per record (#2707)
- **cli**: Check the directory of "space new" on the machine with --machine (#2709)
- **cli**: Refuse --machine with integration (#2710)
- **tui**: A tabs[] preset opens one tab per entry (#2711)
- **notifications**: Do not report remote agents again after a machine reconnect (#2712)
- **github**: A finished pull request action keeps the form of another pull request (#2713)
- **space-panel**: Use the pull request's base for the panel and the file tree (#2714)
- **worktree**: End a hanging git fetch or ls-remote after 60 s (#2708)
- **phone**: Retry a failed start of the machine listener (#2716)
- **spaces**: Drop the answer of an outdated pull request read (#2717)
- **phone**: Keep a typed prompt and its send result over a reconnect (#2718)
- **mcp**: Refuse unknown tool parameters (#2719)
- **changes**: Cancel only the generation of its own tab (#2715)
- **mcp**: The guide says list_spaces returns memory and CPU sums (#2727)
- **tui**: Hide project commands and presets on a --machine server (#2729)
- **release**: Release nothing when no file changed since the latest stable tag (#2733)
- **store**: Refuse the start when server.json cannot be read (#2734)
- **server**: Give up a remote schedule claim after 12 hours (#2736)
- **server**: A PTY host that answers the adoption late is adopted late (#2737)
- **scheduler**: Schedules run again after the system clock was ahead (#2739)
- **ci**: Run every script test and fail on one that no workflow runs (#2735)
- **server**: Keep the command setupPolicy "wait" holds across a restart (#2738)
- **tui**: Offer no task start on a --machine server (#2746)
- **mcp**: Prompt_agent refuses control characters, invisible characters and shell-mode text (#2751)
- **deps**: Zbus 6.9.0, and a dated exception for zbus 5 (#2757) (#2758)
- **mcp**: No grant covers create_space (#2756)


### Documentation
- **triage**: Ask the regression and critical questions in the bug forms (#2691)
- Social preview image for the repository (#2280) (#2643)
- **guide**: The console and TUI pages match the code (#2720)
- **guide**: Document poimen session run and all exit codes (#2721)
- **skills**: Name the real MCP setup and tools in the agent guide (#2723)
- A session leaves the full test run to CI (#2732)
- **roadmap**: Remove ROADMAP.md (#2743)
- **adr**: Accept ADR 0040, 0041 and 0042 (#2745)
- Audit AGENTS.md for what every task needs (#2753)
- Update CHANGELOG.md for v0.89.0 [skip ci]


### Features
- **app**: A click on a Windows notification opens the agent's tab (#2690)
- **server**: A space can have a watch on its pull request (#2689)
- **task**: Clean up merged tasks removes the worktree of a completed Azure DevOps pull request (#2694)
- **server**: Failed checks of a watched pull request prompt the agent of the space (#2695)
- **changes**: A review thread goes to the agent with the pending comments, marked as another person's text (#2693)
- **app**: The switch Watch pull request, shown on the space card and the tab (#2696)
- **changes**: Review threads show below their lines in the diff, the rest is listed apart (#2697)
- **server**: Two caps end the watch of a pull request (#2698)
- **server**: New review comments and a conflict prompt the agent of a watched pull request (#2703)
- **cli**: Poimen wait, read and close for a terminal (#2724)
- **app**: Every prompt of a pull request watch shows in the notification center (#2730)
- **phone**: Remove a paired machine from the phone (#2748)
- **app**: The app starts a crashed poimen-server again once and says so (#2747)
- **server**: A durable log of what agents did through MCP, with confirmations and grants (#2755)


### Performance
- **app**: Back off tokens_watch for a pane without a transcript (#2722)
- **server**: Rebuild the adopted grids at the same time (#2740)


## [0.88.1] — 2026-12-26

### Documentation
- Update CHANGELOG.md for v0.88.1 [skip ci]


## [0.88.0] — 2026-12-26

### Bug Fixes
- **server**: Write a panic of the server and the PTY host to their logs (#2537)
- **worktree**: Say why the cleanup leaves detached worktrees and needs GitHub (#2539)
- **server**: Bound the event queue of a subscriber and pause when accept fails (#2542)
- **worktree**: Clean up merged tasks handles fork pull requests and squash-merged branches (#2546)
- **mcp**: Show the directory and environment of start_shell and mark hidden characters in agent dialogs (#2564)
- **release**: Count rc and beta versions from the latest stable release (#2605)
- **server**: Write nothing to the state directory after a shutdown (#2635)
- **core**: Recognize a replaced session file on Windows by its file index (#2640)


### Documentation
- **adr**: Name the Features built before the freeze in ADR 0043 (#2607)
- **site**: The comparison page adds missing tools and the columns sandbox, sign-in, telemetry and usage limits (#2606)
- Update CHANGELOG.md for v0.88.0 [skip ci]


### Features
- **changes**: Poimen reads a review guide from .agents/state/guide.json (#2608)
- **server**: A Codex CLI session resumes after hibernation and in an ended terminal (#2609)
- **app**: Settings > Backend > Notifications sends a test system notification (#2611)
- **task**: Start task lists the work items of the current iteration for an Azure DevOps repository (#2612)
- **changes**: The Changes tab lists the unresolved review threads of the branch's pull request (#2610)
- **project**: The project file takes verify, verifyPolicy and verifyTimeoutMinutes (#2614)
- **github**: An Azure DevOps pull request row offers Open space and Check out (#2613)
- **changes**: The Changes tab lists the steps of a review guide beside the file list (#2615)
- **app**: Resume session lists the Codex CLI sessions of a directory (#2616)
- **terminal**: A modifier click on a work item link opens the task picker (#2617)
- **app**: A blocked or failed agent shows a system notification while the window is not focused (#2618)
- **server**: A trusted verify command runs after report_done with succeeded (#2619)
- **github**: Agent actions and the run badge on an Azure DevOps pull request row (#2620)
- **settings**: Switches for system notifications in the settings view and the first-run setup (#2622)
- **github**: The built-in agent action Write review guide writes guide.json for a pull request (#2621)
- **changes**: A guide reference opens at its line, and n and p walk the guide (#2624)
- **app**: The tab, the sidebar row and the agent board card show the verify result (#2625)
- **core**: The session file of a Codex CLI session is read as a transcript (#2631)
- **github**: Start task and issue agent actions on an Azure DevOps work item row (#2628)
- **changes**: A step of the review guide can be marked as viewed until its files change (#2623)
- **mcp**: Wait_agent and wait_any wait for the verify and return it (#2627)
- **app**: Chat tab, Output panel, board card and token totals for Codex CLI panes (#2633)
- **server**: VerifyPolicy "return" sends a failed verify back to the agent (#2629)
- **app**: Project: Verify and the tab menu run the verify on demand (#2626)
- **server**: The limits in a Codex CLI session file show in the limit display and count for the start gate (#2637)


### Refactoring
- **ui**: The frame comes from helix-app/workbench (#2536)
- **flow**: The Flow tab draws with helix-flow (#2604)


## [0.87.0] — 2026-12-24

### Documentation
- Update CHANGELOG.md for v0.87.0 [skip ci]


### Features
- **github**: Tell the user when the pull request of a space conflicts (#2514)


### Refactoring
- **test**: Smaller Rust builds, one test binary per crate, nextest and isolated test processes (#2503) (#2511)


## [0.86.1] — 2026-12-24

### Bug Fixes
- **release**: The nfpm download is tested in the Linux jobs only (#2499) (#2500)


### Documentation
- Update CHANGELOG.md for v0.86.1 [skip ci]


## [0.86.0] — 2026-12-24

### Bug Fixes
- **client**: Parallel requests to a machine do not share the ssh connection (#2480) (#2485)
- **demo**: Answer the pull request list and the issue detail (#2488)
- **settings**: Read a config.json with comments everywhere (#2489)
- **github**: Scope buttons and detail pane in a small window (#2490)
- **settings**: Keep the settings page usable in a small window (#2491)


### Documentation
- **guide**: Describe the features the guide does not name yet (#2481) (#2486)
- **site**: Name the further features on the home page and in the README (#2482) (#2484)
- Update CHANGELOG.md for v0.86.0 [skip ci]


### Features
- **sandbox**: Clear limits for sandboxed agents, and safer typed commands and dialogs (#2494) (#2495)


### Performance
- **limits**: The Copilot quota poll reuses the gh token (#2487)


## [0.85.0] — 2026-12-23

### Bug Fixes
- **server**: Mouse movement types text into the shell of a resumed terminal (#2473) (#2474)
- **deps**: Update pinax to v0.19.0 (#2475) (#2476)


### Documentation
- **adr**: Opening an item from partition is built before the freeze (#2426) (#2471)
- Update CHANGELOG.md for v0.85.0 [skip ci]


### Features
- **task**: An item opens from a link, after a question (#2468) (#2477)
- **app**: Poimen:// links open the item in the app (#2469) (#2478)
- **cli**: Poimen open shows an item in the app (#2470) (#2479)


## [0.84.0] — 2026-12-22

### Bug Fixes
- **terminal**: A lost WebGL context can leave a terminal blank (#2420) (#2450)
- **notifications**: Done and blocked can be reported twice (#2419) (#2451)
- **tabs**: The GitHub tab is always named "Pull requests" (#2424) (#2453)
- **sidebar**: The list jumps back to the active row while agents work (#2418) (#2452)
- **github**: Issue titles vanish in a narrow window (#2423) (#2458)
- **server**: A slow terminal start blocks all terminals (#2412) (#2460)
- **test**: The command palette spec fails on macOS (#2449) (#2462)


### Documentation
- **site**: Correct the comparison with other tools (#2430) (#2457)
- Update CHANGELOG.md for v0.84.0 [skip ci]


### Features
- **board**: Answer an agent's question on its card (#2425) (#2461)
- **sidebar**: Show at most three ports on the space card and the rest behind "+N" (#2433) (#2463)
- **runs**: Runners are configured, deliver-loop is not built in (#2431) (#2465)


### Refactoring
- **sidebar**: The step of an agent comes from the token step (#2428) (#2459)
- **settings**: The default labels name no GravionLabs levels (#2429) (#2464)


## [0.83.0] — 2026-12-22

### Bug Fixes
- **prompt-bar**: Typed text is lost on a tab switch (#2413) (#2436)
- **worktree**: "Clean up merged tasks" can delete untracked files (#2409) (#2435)
- **server**: A one-column terminal hangs or aborts the server (#2408) (#2437)
- **store**: One unreadable entry drops the whole server.json (#2410) (#2439)
- **github**: An unsaved issue edit is dropped without asking (#2415) (#2438)
- **settings**: Saving replaces a symlinked config.json (#2421) (#2440)
- **github**: The "Closed" filter can show open issues (#2416) (#2442)
- **scripts**: Quitting does not ask about edited scripts (#2422) (#2445)
- **changes**: The comment box is emptied when the agent edits the file (#2414) (#2443)
- **spaces**: Slow git holds back every snapshot refresh (#2417) (#2444)
- **server**: A slow git stalls input in every terminal (#2411) (#2446)


### Documentation
- Update CHANGELOG.md for v0.83.0 [skip ci]


### Features
- **shell**: A button with the app icon at the bottom left opens the command palette (#2384) (#2406)


### Performance
- **github**: Closed issues take their pull requests from the pinax mirror (#2404) (#2434)


### Refactoring
- **runs**: Remove the fallback to the deliver loop's status.json (#2427) (#2447)


## [0.82.0] — 2026-12-21

### Documentation
- Update CHANGELOG.md for v0.82.0 [skip ci]


### Features
- **github**: A setting turns the pinax issue mirror on or off (default on) (#2397) (#2401)
- **server**: Write the resource samples to a documented samples file (#2398) (#2402)


## [0.81.0] — 2026-12-21

### Documentation
- Update CHANGELOG.md for v0.81.0 [skip ci]


### Features
- **machines**: Keep this machine awake while a connected machine works (#2399)


## [0.80.0] — 2026-12-20

### Documentation
- **guide**: Check the guide and screenshots against the phone app Feature (#2174) (#2390)
- Update CHANGELOG.md for v0.80.0 [skip ci]


### Features
- **phone**: Local notifications when an agent waits or is done (#2000) (#2375)
- **github**: The GitHub view shows the age of the issues and refreshes them on request (#2385) (#2392)


### Performance
- **github**: Github_issues::load reads issues from the pinax mirror (#2383) (#2391)


## [0.79.0] — 2026-12-20

### Bug Fixes
- **release**: A new release is public as Latest without assets until it is re-drafted (#2301) (#2358)
- **settings**: An unsaved entry in a settings editor is lost when you leave it (#2323) (#2359)
- **spaces**: Match a space by its own directory, not by where its terminals run (#2369) (#2370)
- **phone**: A machine is reported connected before its last-seen time is set (#2364) (#2365)
- **phone**: A temporary Android Keystore error makes the app ask to pair again (#2363) (#2366)
- **server**: Schedule test reads the runner's at-start.json before the runner has written it (#2362) (#2368)
- **worktrees**: Remove the worktree of a squash-merged worker branch (#2256) (#2372)


### Documentation
- **site**: Correct signing, phone, AUR and other stale statements (#2281) (#2371)
- Update CHANGELOG.md for v0.79.0 [skip ci]


### Features
- **deliver**: Start an agent with a prompt of your own from the deliver dialog (#2107) (#2377)
- **server**: Sandbox settings name secrets and the proxy terminates TLS for their hosts only (#2373) (#2378)
- **server**: 1Password secrets for sandboxed agents through srt credential injection (#2179) (#2380)
- **server**: Resolve sandbox secrets with op.exe through WSL interop (#2374) (#2381)


## [0.78.1] — 2026-12-19

### Bug Fixes
- **tabs**: The tab of a pane that another client closed stays open with "Stream closed" (#2315) (#2355)


### Documentation
- Update CHANGELOG.md for v0.78.1 [skip ci]


## [0.78.0] — 2026-12-19

### Bug Fixes
- **e2e**: Pnpm e2e and pnpm screenshots fail on macOS because Cmd chords are left to the native menu (#2311) (#2335)
- **changes**: Discard during a rebase drops the user's change from the branch (#2293) (#2338)
- **github**: Closing the marked issues in bulk asks for no confirmation (#2314) (#2340)
- **app**: Drafts in a tab are lost when you switch to another tab (#2298) (#2329)
- **mcp**: A waiting tool call blocks every other request and cannot be cancelled (#2303) (#2343)
- **menu**: A Cmd shortcut for Toggle Project Files, Changes or Checks does nothing on macOS (#2312) (#2333)
- **ci**: The release PR's merged tree is never built before the merge (#2302) (#2336)
- **layout**: Below about 1000 px the window overflows, the project panel is cut off and status bar texts overlap (#2309) (#2341)
- **github**: Escape in the GitHub tab discards the edits of an issue (#2313) (#2347)
- **changes**: The Changes base is origin/release/next even when the pull request targets main (#2317) (#2346)
- **onboarding**: The Tools step says "missing" for a tool that is installed but not signed in (#2310) (#2330)
- **release**: Release.yml has no timeouts, a hung job blocks later releases and leaves a tag without a release (#2300) (#2337)
- **terminal**: On Windows and Linux app shortcuts do nothing while a terminal has the focus (#2306) (#2349)
- **app**: The webview runs without a content security policy and markdown loads remote images (#2305) (#2344)
- **server**: A second server on another socket path takes over the hosts and the first drops its terminals (#2295) (#2348)
- **app**: The webview runs without a content security policy and markdown loads remote images (#2305) (#2352)
- **mcp**: Wait_any and wait_agent on a terminal without an agent status return gone at once (#2304) (#2350)
- **tabs**: Alt+Arrow moves the pane focus in a split tab instead of the cursor by word (#2307) (#2353)
- **server**: Lock order cycle between awake, inner and subscribers can deadlock the server (#2297) (#2354)
- **commit-message**: Generate commit message fails on Windows with a harness installed through npm (#2318) (#2351)


### Documentation
- Update CHANGELOG.md for v0.78.0 [skip ci]


### Features
- **sandbox**: Sandbox checks carry their fix command as a separate field (#2276) (#2339)
- **sandbox**: Sandbox > Setup as numbered steps with copyable fix commands (#2324) (#2345)


## [0.77.0] — 2026-12-19

### Bug Fixes
- Close a remote space from "Close space" (#2277) (#2278)
- **release**: Carry the released version to release/next (#2287)
- **release**: Carry version 0.76.1 to release/next (#2289) (#2290)
- **pty-host**: Closing a terminal on macOS leaves older processes of its tree running (#2294) (#2325)
- **site**: The .deb download button links the CLI package instead of the app (#2299) (#2328)
- **sidebar**: The Spaces head and the filter scroll away with the list (#2308) (#2331)
- **server**: Terminal.list runs ps and lsof under the state lock without a timeout (#2296) (#2332)
- **terminal**: A pane whose process exits takes the focus from the pane you type in (#2316) (#2334)


### Documentation
- **guide**: Sandboxed agents on Windows through WSL (#2178) (#2271)
- Update CHANGELOG.md for v0.77.0 [skip ci]


### Features
- **console**: Poimen doctor checks the WSL sandbox setup (#2177) (#2265)
- **server**: Sandbox profiles hide Windows from agents in WSL (#2176) (#2266)
- **phone**: Phone app shell that pairs and connects through the relay (#1997) (#2272)
- **phone**: Spaces and agents of each paired machine (#1998) (#2274)
- **phone**: Answer a waiting agent and prompt an idle one (#1999) (#2291)
- **phone**: Device key in the Android Keystore and the iOS Keychain (#2267) (#2319)


### Performance
- **server**: The GitHub trigger poller revalidates its reads with ETags (#2288) (#2292)


### Refactoring
- **settings**: Sandbox state only on Sandbox > Setup, not on the Machines page (#2275) (#2327)


### Security
- **phone**: Build the phone app for Android and iOS in CI (#2264) (#2326)


## [0.76.2] — 2026-12-19

### Documentation
- **site**: Home hero in the amber of the icon on the brand backdrop (#2285)
- Update CHANGELOG.md for v0.76.2 [skip ci]


## [0.76.1] — 2026-12-19

### Bug Fixes
- License poimen under MIT OR Apache-2.0 (#2282)


### Documentation
- Update CHANGELOG.md for v0.76.1 [skip ci]


## [0.76.0] — 2026-12-19

### Documentation
- Update CHANGELOG.md for v0.76.0 [skip ci]


### Features
- **server**: Pair a phone through the relay: machine id in the offer and pairing streams (#2268) (#2269)


## [0.75.0] — 2026-12-18

### Documentation
- Guide to self-host the relay and pair a phone (#2002) (#2262)
- Update CHANGELOG.md for v0.75.0 [skip ci]


### Features
- **settings**: A Sandbox settings group with Setup, Profiles and Hosts (#2257) (#2261)


## [0.74.2] — 2026-12-18

### Bug Fixes
- **sandbox**: Poimen session run and the console ignore the sandbox profile; settings fixture missing (#2246) (#2248)
- **sandbox**: One validator for the user's sandbox hosts (#2165) (#2249)
- **updater**: Install the current update instead of the one found by an old check (#2252) (#2254)
- **updater**: Take the install outcome from the command result (#2258) (#2259)


### Documentation
- **site**: A guide page for the TUI with the console video (#2244) (#2245)
- **guide**: Check the guide and screenshots against the agent sandbox Feature (#2173) (#2255)
- Update CHANGELOG.md for v0.74.2 [skip ci]


## [0.74.1] — 2026-12-18

### Documentation
- Update CHANGELOG.md for v0.74.1 [skip ci]


## [0.74.0] — 2026-12-18

### Documentation
- Update CHANGELOG.md for v0.74.0 [skip ci]


### Features
- **settings**: Low CPU share switch on the settings page and in the guide (#2230) (#2237)
- **server**: Terminals at a lower priority on macOS and Windows (#2229) (#2240)
- **settings**: Sandbox profile in settings, task modes and agent scripts (#2164) (#2242)
- **runs**: Denied hosts of a sandboxed agent as run events (#2165) (#2238)


## [0.73.0] — 2026-12-18

### Documentation
- **site**: Show the app tour video large below the home hero (#2231) (#2233)
- **guide**: Check the guide and screenshots against the gh-aw Feature (#2172) (#2234)
- Update CHANGELOG.md for v0.73.0 [skip ci]


### Features
- **server**: Low CPU and I/O weight on the systemd scopes of terminals, with a setting (#2228) (#2235)
- **scripts**: Keep previews of triggered gh-aw runs across a server restart (#2217) (#2232)


## [0.72.0] — 2026-12-18

### Documentation
- **site**: App icon in the home hero, app tour as the first look-around tab (#2222) (#2223)
- Update CHANGELOG.md for v0.72.0 [skip ci]


### Features
- **sandbox**: Set up srt from the app, locally and on remote machines (#2204) (#2224)
- **scripts**: Keep previews of triggered gh-aw runs across a server restart (#2217) (#2225)


## [0.71.0] — 2026-12-18

### Documentation
- Update CHANGELOG.md for v0.71.0 [skip ci]


### Features
- **scripts**: Safe outputs of triggered gh-aw runs as a preview to approve (#2200) (#2215)
- **server**: Start agent processes under srt by sandbox profile (#2163) (#2220)


## [0.70.0] — 2026-12-18

### Documentation
- **site**: App tour video in the home hero (#2209) (#2216)
- Update CHANGELOG.md for v0.70.0 [skip ci]


### Features
- **sandbox**: Shared srt lookup and verified download with poimen sandbox setup (#2203) (#2212)
- **scripts**: Gh-aw event triggers through the bot polling (#2193) (#2213)


## [0.69.0] — 2026-12-18

### Bug Fixes
- The CPU load of a terminal shows far above 100 % for short-lived processes (#2190) (#2196)


### Documentation
- **guide**: The agent sandbox, marked experimental (#2167) (#2197)
- **site**: Mark the organization build as experimental (#2207) (#2210)
- **site**: Home page with six cards, tabs and the download at the end (#2208) (#2211)
- Update CHANGELOG.md for v0.69.0 [skip ci]


### Features
- **scripts**: Gh-aw schedules through the scheduler (#1890) (#2198)
- **console**: Poimen doctor checks the sandbox dependencies (#2166) (#2199)


## [0.68.3] — 2026-12-18

### Bug Fixes
- **site**: The video setup takes the newest release whose assets are uploaded (#2192)


### Documentation
- Update CHANGELOG.md for v0.68.3 [skip ci]


## [0.68.2] — 2026-12-18

### Bug Fixes
- **site**: The home page test accepts the app tour as a video with posters (#2186)


### Documentation
- **site**: Home page with the pitch of the README (#2170) (#2180)
- **site**: Code signing policy on the download and home page (#2187) (#2188)
- **site**: Guide to build poimen for your organization (#2076) (#2185)
- Update CHANGELOG.md for v0.68.2 [skip ci]


## [0.68.1] — 2026-12-18

### Documentation
- **guide**: Paired devices in the settings, label icons and leading labels (#2169)
- **adr**: Accept the 1.0 scope ADR and renumber it to 0043 (#2158)
- **adr**: Sandbox profiles for agent processes (#2161)
- Update CHANGELOG.md for v0.68.1 [skip ci]


## [0.68.0] — 2026-12-17

### Documentation
- **guide**: Describe the GitHub Agentic Workflows support and mark it experimental (#2112) (#2125)
- **adr**: Define what poimen 1.0 promises (#2073) (#2099)
- **adr**: Set the status of every ADR to what is built and decided (#2148) (#2151)
- **adr**: Consolidate the scripts and runs ADRs and record the Flow and Events source order (#2144) (#2153)
- **adr**: Consolidate the ADRs on agents started without asking: grant, worktree workers, other spaces (#2145) (#2154)
- **adr**: Consolidate the early backend, console and GitHub views ADRs, with herdr as history (#2146) (#2155)
- **adr**: 1.0 scope and release gate from own use (#2156)
- Update CHANGELOG.md for v0.68.0 [skip ci]


### Features
- **runs**: Start, try and cancel gh-aw workflows on GitHub from poimen (#1892) (#2123)
- **scripts**: Preview and apply the safe outputs of a local gh-aw run (#2111) (#2127)
- **runs**: Tokens and cost per gh-aw workflow over a chosen period (#2114) (#2128)
- **server**: Connect to a configured relay and serve paired devices (#1994) (#2116)


## [0.67.0] — 2026-12-17

### Documentation
- Update CHANGELOG.md for v0.67.0 [skip ci]


### Features
- **runs**: Show the gh-aw cloud runs of a repository in the Runs view (#1891) (#2117)
- **scripts**: Collect the safe outputs of a local gh-aw run through a local MCP server (#1889) (#2118)
- **board**: Gh-aw cloud runs on the agent board and in the notifications (#2113) (#2121)


## [0.66.1] — 2026-12-17

### Bug Fixes
- Systemd-oomd kills all terminals of a server instance because they share its scope (#2097) (#2108)


### Documentation
- Update CHANGELOG.md for v0.66.1 [skip ci]


## [0.66.0] — 2026-12-17

### Documentation
- Update CHANGELOG.md for v0.66.0 [skip ci]


### Features
- **settings**: Turn the GravionLabs Deliver features off (#2080) (#2102)
- **github**: Icons for issue labels and levels (#2084) (#2105)


## [0.65.1] — 2026-12-17

### Bug Fixes
- **flow**: A script's run graph is replaced by the Claude session that runs inside the pane (#2068) (#2101)


### Documentation
- Update CHANGELOG.md for v0.65.1 [skip ci]


## [0.65.0] — 2026-12-17

### Documentation
- Update CHANGELOG.md for v0.65.0 [skip ci]


### Features
- **github**: Run gh against the host of the repository (#2082) (#2094)
- **runs**: Milestone overview as a tree of any depth (#2081) (#2089)
- **github**: Configurable leading labels; hierarchy only from sub-issues (#2083) (#2096)


## [0.64.0] — 2026-12-17

### Documentation
- **runs**: Document run.events as a public, versioned format (#2079) (#2085)
- Update CHANGELOG.md for v0.64.0 [skip ci]


### Features
- **updater**: Build switch POIMEN_UPDATES=off (#2074) (#2087)
- **github**: Parse remotes of configured GitHub Enterprise Server hosts (#2077) (#2091)


## [0.63.1] — 2026-12-17

### Bug Fixes
- **app**: A failed Confirm of a pairing request no longer leaves the devices page stuck (#2066)
- **server**: Answer a question only while the screen shows its dialog (#2067)


### Documentation
- Update CHANGELOG.md for v0.63.1 [skip ci]


## [0.63.0] — 2026-12-16

### Bug Fixes
- Small buttons of the Changes header have one height and Base keeps its gap (#2042, #2043) (#2048)
- **mcp**: Prompt_agent submits its prompt to a done Claude Code agent (#2041) (#2058)
- **build**: Cargo.lock carries the workspace version for poimen-link and poimen-relay


### Documentation
- README as a short landing page (#2016) (#2034)
- Update CHANGELOG.md for v0.63.0 [skip ci]


### Features
- **deliver**: The Deliver dialog starts the new loop (#2033) (#2035)
- **scripts**: VHS tape of the poimen console with demo agents (#2013) (#2040)
- **scripts**: Record the app tour on the demo backend with Playwright (#2012) (#2039)
- **server**: Device connections that may call only a closed list of methods (#1987) (#2045)
- **relay**: Self-hostable poimen-relay that joins two outbound connections (#1992) (#2044)
- **github**: Run a gh-aw workflow on the chosen issue or pull request (#1976) (#2047)
- **server**: Server key, paired device list and revoke (#1990) (#2046)
- **server**: QR pairing offer with a check code (#1991) (#2051)
- **server**: Agent.prompt request that refuses commands and control characters (#1988) (#2052)
- **console**: Poimen devices pair, list and revoke (#1996) (#2054)
- **app**: Paired devices in the settings: relay, QR pairing, revoke (#1995) (#2055)
- **server**: Agent questions with choices and agent.answer (#1989) (#2056)


## [0.62.0] — 2026-12-15

### Documentation
- Accept ADR 0037 and amend ADR 0008 for paired phones (#1986) (#2026)
- **launch**: Blog post on terminals that survive restarts (#2022) (#2028)
- **site**: Comparison page of poimen and other agent managers (#2018) (#2030)
- Move the README reference into the guide and CONTRIBUTING.md (#2015) (#2031)
- Update CHANGELOG.md for v0.62.0 [skip ci]


### Features
- **site**: Video component and a home page video slot (#2011) (#2027)
- **scripts**: Generate the PKGBUILD and .SRCINFO of poimen-bin (#2019) (#2029)


## [0.61.0] — 2026-12-15

### Bug Fixes
- **preview**: The header actions of a file preview are small icon buttons (#1955) (#1957)


### Documentation
- Update CHANGELOG.md for v0.61.0 [skip ci]


### Features
- Verify-poimen skill generated by app-verification and proven once (#1913) (#1943)
- **scripts**: List and run gh-aw workflows locally as agent script runs (#1888) (#1977)


## [0.60.0] — 2026-12-14

### Documentation
- Update CHANGELOG.md for v0.60.0 [skip ci]


### Features
- **site**: Build the docs site with Astro Starlight and helix-starlight (#1932) (#1978)


## [0.59.3] — 2026-12-13

### Documentation
- Split agents-and-hooks.md by topic and make it an index (#1948) (#1967)
- Split spaces-and-layouts.md by topic and make it an index (#1949) (#1969)
- Split transcripts-and-runs.md by topic and make it an index (#1950) (#1970)
- Split settings.md by topic and make it an index (#1951) (#1971)
- Split changes-and-git.md by topic and make it an index (#1952) (#1972)
- Split github.md, remote-machines.md and ci-and-releases.md by topic and make each an index (#1953) (#1973)
- Split frontend.md by topic (part 2: tests, controls, dialogs) and make it an index (#1954) (#1974)
- Update CHANGELOG.md for v0.59.3 [skip ci]


## [0.59.2] — 2026-12-13

### Documentation
- Split backend-and-server.md by topic and make it an index (#1946) (#1963)
- Split console.md by topic and make it an index (#1947) (#1965)
- Update CHANGELOG.md for v0.59.2 [skip ci]


## [0.59.1] — 2026-12-13

### Documentation
- A note in docs/agents/ only for what code, test or ADR does not show (#1956) (#1960)
- Split frontend.md by topic (part 1: shell, cards, boards) (#1945) (#1961)
- Update CHANGELOG.md for v0.59.1 [skip ci]


## [0.59.0] — 2026-12-13

### Bug Fixes
- **server**: A flood above 64 MiB loses terminal output (#1882) (#1933)


### Documentation
- **adr**: GitHub Agentic Workflows in poimen (#1887) (#1928)
- AGENTS.md fits the 8000-character budget and the ratchet holds it (#1912) (#1935)
- **adr**: Accept ADR 0038 with per-item approval, a poll interval setting and act after the spike (#1934)
- Update CHANGELOG.md for v0.59.0 [skip ci]


### Features
- Pnpm check:changed prints failures only and one line on a pass (#1921) (#1938)
- Check:changed runs the tests of the change before a push, the full suite and the build stay in CI (#1922) (#1939)


### Refactoring
- The ratchets run on the shared runner of the ratchet skill, and the usage specs join it (#1917) (#1940)


## [0.58.2] — 2026-12-12

### Bug Fixes
- **worktree**: Run the cleanup command with PowerShell 7 when installed (#1876) (#1925)
- Multi-repo task spaces never show their repositories, the server sends no Space.repos (#1907) (#1926)


### Documentation
- Update CHANGELOG.md for v0.58.2 [skip ci]


## [0.58.1] — 2026-12-10

### Bug Fixes
- **ui**: Primary buttons keep helix-ui's primary without a color scheme (#1905) (#1906)
- Flow view stays empty for Claude Code panes that report through OSC 7501 (#1896) (#1897)


### Documentation
- **site**: User guide in the style of the Nixe site, with a screenshot on every page (#1898) (#1908)
- Update CHANGELOG.md for v0.58.1 [skip ci]


## [0.58.0] — 2026-12-09

### Bug Fixes
- **flow**: Tooltips, icon button and retry of the worker expand control (#1696)
- **flow**: Error message and no loading flash on a worker node (#1696)
- **ci**: Yanked serde 1.0.229 and the previous-release protocol expectation (#1696)


### Documentation
- Update CHANGELOG.md for v0.58.0 [skip ci]


### Features
- **flow**: Expand a worker of a script's run into its agent session (#1696)
- **flow**: Expand a worker of a script's run into its agent session (#1696) (#1894)


## [0.57.0] — 2026-12-08

### Bug Fixes
- **activity-bar**: The item of the active tab view is highlighted, not the sidebar view (#1820) (#1822)
- **deps**: Update serde_json to 1.0.157 for two advisories (#1825) (#1826)
- Attach controller test fails under load (#1487) (#1821)
- Unit tests leak their temp directory when they fail (#1486) (#1824)
- **ui**: Show the focus ring of a set dropdown on keyboard focus only (#1832) (#1849)
- **server**: Unit tests of poimen-server remove their temp directory when they fail (#1593) (#1856)
- **console**: Unit tests of poimen-console and poimen-client remove their temp directory when they fail (#1594) (#1858)
- **release**: Name all binaries of the Linux server archive for the channel and add the console (#1520) (#1885)
- **deps**: Update dependency dompurify to v3.5.0 [security]


### Documentation
- **adr**: Windows as a remote machine (#1383) (#1852)
- **adr**: Bots with a home, polled GitHub triggers and limits (#1840) (#1862)
- **adr**: How a phone app and a self-hosted relay would fit ADR 0008 (#1846) (#1863)
- Update CHANGELOG.md for v0.57.0 [skip ci]


### Features
- **limits**: Start gate for app starts and prompt_agent turns (#1804) (#1828)
- **github**: Collapse and expand the repositories of the GitHub view (#1829) (#1830)
- **ui**: Set filters and selected options show the accent color (#1831) (#1834)
- **github**: Collapse and expand the repositories of the GitHub view (#1829) (#1833)
- **ui**: Mark the set filters of GitHub, Changes, Start task and the file tree (#1832) (#1836)
- **machines**: Install the console on a machine and document attaching from a phone (#1018) (#1850)
- **machines**: Paste an image and drop files on a remote pane (#1013) (#1851)
- **tui**: Ranked fuzzy filter and recently used entries in the palette (#1468) (#1853)
- Use the Helix splitter for the resizable areas (#1683) (#1857)
- **limits**: API-key budgets as a limit source (#1809) (#1861)
- **bots**: GitHub triggers of a bot in the script, the trust dialog and the lists (#1842) (#1864)
- **limits**: Gate opencode at its API-key budget (#1847) (#1865)
- **transcripts**: Messages of the main agent for a chat view (#1844) (#1867)
- **bots**: Create a bot with a home, identity and memory (#1841) (#1866)
- **bots**: Poll GitHub and start a bot on its events (#1843) (#1869)
- **azure-devops**: Pull requests in the GitHub view (#1718) (#1860)
- **machines**: ConPTY terminals, paths and worktrees on a Windows machine (#1613) (#1859)
- **azure-devops**: Work items of the current iteration in the GitHub view (#1848) (#1870)
- **machines**: Agent hooks and docs for Windows machines (#1614) (#1871)
- **machines**: MacOS as a remote machine (#1015) (#1854)
- **chat**: Show an agent as a read-only chat with the prompt bar (#1845) (#1868)
- **machines**: Install the server on a Windows machine over ssh (#1612) (#1873)


### Performance
- **protocol**: Measure the cost of base64 PTY bytes on both hops (#1615) (#1881)


### Refactoring
- **machines**: Remove the server install on Windows machines (#1874) (#1877)
- **machines**: Remove Windows as a remote machine (#1875) (#1880)


## [0.56.1] — 2026-12-07

### Documentation
- **release**: The manual test runs with tauri dev, no pre-release is built (#1817)
- Update CHANGELOG.md for v0.56.1 [skip ci]


## [0.56.0] — 2026-12-07

### Bug Fixes
- **sidebar**: Memory and CPU of a pane row are text, its activity button opens the processes (#1792) (#1793)
- **tab-head**: A remote tab shows a wrapping port tag and the machine twice (#1801) (#1802)
- **ports**: An agent's own loopback port is shown as a port of its terminal (#1800) (#1803)


### Documentation
- Link the loop machine setup from the Runs guides and the README (#1761) (#1807)
- Update CHANGELOG.md for v0.56.0 [skip ci]


### Features
- **mcp**: Starts in another space without asking behind a setting (ADR 0034) (#1791) (#1795)
- **repos**: Organization view of a source root and Fetch all (#1719) (#1796)
- **limits**: Claude Code limit source from rate_limit_event readings (#1509) (#1799)
- **limits**: Start gate: no new agents for an account at its threshold (#1510) (#1805)
- **deliver**: Stop a run and answer its attentions with run commands (#747) (#1806)
- **deliver**: Control a run on a remote machine through its server (#1600) (#1808)
- **limits**: Pause agents at a turn boundary through a harness hook (#1511) (#1810)
- **mcp**: Limit_state tool for runs poimen did not start (#1513) (#1811)
- **limits**: Show the limit state in the pane, the space and the status bar (#1512) (#1813)
- **limits**: Copilot premium request quota as a limit source (#1514) (#1814)
- **limits**: Signal fallback to pause an agent without a harness hook (#1628) (#1815)
- **limits**: Rate_limit_event readings reported by stream-json runs (#1798) (#1816)


### Security
- Renovate opens one grouped pull request on release/next (#1680) (#1682)


## [0.55.0] — 2026-12-06

### Bug Fixes
- **icons**: The Scripts tab uses the icon of nixe's Scripts view (#1758) (#1759)
- **console**: Poimen no longer aborts when its terminal window is closed (#1773) (#1775)
- The Prompt field of the script editor is two lines high (#1755) (#1772)
- CPU and memory in the space card still open the process overview, only the header button should (#1763) (#1786)


### Documentation
- **adr**: Accounts per agent provider (#1350) (#1749)
- **adr**: Browser pane for agents (#1353) (#1751)
- **adr**: Limit-aware pause of agents per harness account (#1508) (#1764)
- **adr**: Starts in another space without asking behind a setting (#1769) (#1770)
- **runs**: A GitHub App for the sessions of several loops, with the setup wizard as an example (#1757) (#1784)
- **scripts**: Cleanup-merged-branches as a worked example with its helper (#1760) (#1785)
- Update CHANGELOG.md for v0.55.0 [skip ci]


### Features
- **github**: Turn on auto-merge for a pull request (#1342) (#1750)
- **harness**: Start Claude Code with a chosen account (#1351) (#1754)
- **hooks**: Agent status from Codex CLI (#1380) (#1753)
- **mcp**: A second worker of a worktree splits its tab (#1549) (#1766)
- **hooks**: Agent status from opencode (#1382) (#1765)
- **mcp**: Start_agent starts a worktree detached at a commit (#1586) (#1767)
- **mcp**: Grants and cross-space confirmations as MCP tasks (#1601) (#1768)
- **settings**: Add a Claude account with poimen's hooks and a login shell (#1602) (#1774)
- **hooks**: Agent status from Gemini CLI (#1381) (#1762)
- **scripts**: CodeMirror with YAML front matter in the Advanced mode of the script editor (#1756) (#1783)
- **sidebar**: Remove the sort entries from the space context menu (#1777) (#1787)
- **mcp**: Start_agent takes a cwd inside the target space (#1771) (#1782)
- **mcp**: Serve the orchestration skill over the MCP skills extension (#1303) (#1748)
- **sidebar**: Group the space context menu by purpose, Close space last (#1778) (#1788)
- **sidebar**: Group the pane context menu like the space menu (#1779) (#1789)
- **sidebar**: Show shortcuts in the space and pane context menus (#1780) (#1790)


## [0.54.0] — 2026-12-06

### Bug Fixes
- **quit**: The app cannot be closed when the webview does not answer a close request (#1537) (#1736)
- **file-tree**: The Ignored button overflows the panel next to the scrollbar, use an icon (#1572) (#1737)
- **e2e**: The space panel test answers preview_read (#1745) (#1746)


### Documentation
- **adr**: Authority levels, strict manifest, pinned installs and network isolation in ADR 0007 (#1010) (#1740)
- Update CHANGELOG.md for v0.54.0 [skip ci]


### Features
- **changes**: Send a text selection in the diff or preview to an agent (#1323) (#1727)
- **changes**: All changed files in one scrolling diff (#1322) (#1726)
- **file-preview**: Line menu with copy path:line and copy remote URL (#1325) (#1730)
- **changes**: Line counts split into source, tests and generated (#1324) (#1729)
- **changes**: Conflict markers highlighted, next and previous conflict (#1327) (#1731)
- **changes**: Show and abort a merge, rebase, cherry-pick or revert in progress (#1329) (#1732)
- **changes**: Edit the new side of the diff (#1338) (#1733)
- **changes**: Resolve the conflicts of a file with an agent (#1328) (#1734)
- **file-preview**: Find, replace and go to line in the editor (#1339) (#1735)
- **mcp**: Speak MCP 2026-07-28 next to the older revisions (#1300) (#1739)
- **flow**: A script's run as a graph in Flow (#1695) (#1741)
- **runs**: Deliver.worker events reach the app as run rows (#1738) (#1744)
- **mcp**: Long waits as MCP tasks (#1301) (#1742)
- **changes**: Stack a pull request on the branch of another (#1341) (#1743)
- **mcp**: Agent and run events over the MCP events extension (#1302) (#1747)


## [0.53.0] — 2026-12-05

### Bug Fixes
- **status-bar**: The connection dot stands apart from its label (#1698) (#1699)
- Port tag in the space card is too large and stays visible when the details are hidden (#1689) (#1705)
- The process overview of a space has no control in the card header and the MB chip opens it only sometimes (#1692) (#1708)
- The Project panel heading does not name the view it shows (#1693) (#1706)
- Flow shows no flow while a shell or script tab is active, though the space runs an agent (#1694) (#1709)
- Tab headers, agent board and jump palette show other agent icons than the sidebar (#1707) (#1711)
- **tui**: A click on a tab in the tab bar does nothing (#1704) (#1710)
- **release**: CHANGELOG lists every commit of a squash merge as its own entry (#1377) (#1714)


### Documentation
- One sentence per line in README, AGENTS.md and docs/agents (#1675) (#1703)
- Update CHANGELOG.md for v0.53.0 [skip ci]


### Features
- **azure-devops**: Az client in poimen-core (#1716) (#1720)
- **settings**: Source roots in the settings and the Explorer (#1715) (#1721)
- **azure-devops**: Pull request of a branch and create a pull request (#1001) (#1724)
- **repos**: Repository list and clone per source root (#1717) (#1725)


### Refactoring
- Move the Tauri commands of lib.rs into area modules (#1659) (#1701)


## [0.52.0] — 2026-12-05

### Bug Fixes
- Claude and Copilot agent icons read as feather and compass, not as agents (#1684) (#1685)
- **tui**: Mouse motion over the console types no characters (#1449) (#1686)
- **server**: Previous-release expects the protocol of v0.51.0 (#1687) (#1688)
- Release/next is red (ci) (#1690) (#1691)


### Documentation
- **adr**: Azure DevOps access and source roots (#1378) (#1677)
- Update CHANGELOG.md for v0.52.0 [skip ci]


### Features
- **app**: Restart an outdated poimen-server automatically when no terminal is lost (#1293) (#1679)
- **worktree**: Copy listed ignored files into a new task worktree (#1379) (#1681)


## [0.51.0] — 2026-12-05

### Bug Fixes
- **demo**: Answer skill_stubs_plan in the demo backend (#1651) (#1652)


### Documentation
- **adr**: Multi-repo task spaces and repository groups (#1435) (#1642)
- Update CHANGELOG.md for v0.51.0 [skip ci]


### Features
- **server**: Register and list schedules of agent scripts (#1096) (#1620)
- **scripts**: Schedule consent in the trust dialog and registration with the server (#1357) (#1622)
- **remote**: List and run agent scripts of a remote space (#1097) (#1619)
- **server**: Fire registered schedules of agent scripts (#1597) (#1623)
- **board**: Agent card with last messages, open question, repository, machine and pull request (#1370) (#1631)
- **board**: Live terminal preview from a card, open its tab (#1371) (#1629)
- **server**: User-defined status of a space in the protocol and server.json (#1374) (#1633)
- **server**: Listening ports per terminal from its process tree (#1375) (#1634)
- **ui**: Show the model tier of an agent pane as bars (#1397) (#1635)
- **task-start**: A started task opens in the start lane of the space board (#1605) (#1638)
- **server**: CPU load per terminal (#1607) (#1640)
- **sidebar**: Ports on the space and the tab, open in the browser (#1376) (#1636)
- **board**: Search, filters and stale status on the agent board (#1372) (#1630)
- **server**: List the processes of a terminal with memory and CPU (#1608) (#1641)
- **console**: Poimen skills get serves the guides bundled with the binary (#1344) (#1643)
- **config**: Repository groups in the user config and the sidebar (#1436) (#1644)
- **skills**: Install the stubs and update untouched copies (#1345) (#1645)
- **task-start**: Create the worktrees of a multi-repo task with rollback and a task record (#1437) (#1646)
- **changes**: Changes and pull requests per repository in a multi-repo space (#1439) (#1647)
- **agent**: Start agents in a multi-repo space with all repositories in reach (#1438) (#1648)
- **task-start**: Start a multi-repo task from the palette, a repository group and the Explorer (#1595) (#1650)
- **server**: Memory of a terminal as PSS on Linux, marked PSS or RSS (#1606) (#1639)
- **board**: Space board with drag between status lanes (#1603) (#1637)
- **task-start**: Clean up a multi-repo task (#1440) (#1649)
- **server**: Peak and short history of a terminal's resource use (#1609) (#1662)
- **sidebar**: CPU, process list and last peak of a terminal (#1611) (#1666)
- **settings**: Edit the lanes of the space board (#1604) (#1663)
- **space-panel**: Collapse the right panel from a rail like the left side and call it Project (#1562) (#1668)
- **server**: Hand due schedules of remote scripts to a connected app (#1359) (#1671)
- **scripts**: Schedules in the Scripts tab and the settings (#1358) (#1672)
- **remote**: Start scheduled remote scripts from the app (#1599) (#1674)
- **space-panel**: Show one view at a time in the right panel with a rail item per view (#1632) (#1669)
- **mcp**: Resource use of terminals readable through MCP (#1610) (#1676)


### Refactoring
- **ui**: Global styles without raw button and input selectors for helix-lint 22.15 (#1664) (#1673)


## [0.50.0] — 2026-12-03

### Bug Fixes
- **ci**: Issues runs on pull_request instead of pull_request_target (#1618)


### Documentation
- **adr**: User-defined status of a space and a space board (#1373) (#1588)
- Update CHANGELOG.md for v0.50.0 [skip ci]


### Features
- **board**: Agent board with the lanes Needs you, Working, Done and Idle (#1369) (#1587)
- **scripts**: Run an agent script from the palette and the Scripts tab (#1094) (#1592)
- **scripts**: Pin agent scripts as buttons in the space toolbar (#1317) (#1616)


## [0.49.0] — 2026-12-03

### Documentation
- Update CHANGELOG.md for v0.49.0 [skip ci]


### Features
- **server**: Report the model of an agent from the Claude Code hooks (#1396) (#1585)


## [0.48.0] — 2026-12-02

### Bug Fixes
- **mcp**: A report already read with wait_agent, wait_any or read_agent is typed into the lead (#1574) (#1578)
- **deps**: Update the yanked pin-project-lite to 0.2.19 (#1582) (#1583)


### Documentation
- Update CHANGELOG.md for v0.48.0 [skip ci]


### Features
- **ui**: A worker pane shows one line #<n> <role>, details in a tooltip (#1575) (#1579)


## [0.47.1] — 2026-12-01

### Documentation
- Update CHANGELOG.md for v0.47.1 [skip ci]


## [0.47.0] — 2026-12-01

### Bug Fixes
- **sidebar**: Cut the state word before the space name (#1560) (#1564)
- **terminal**: The search bar fits a narrow pane (#1561) (#1565)


### Documentation
- Update CHANGELOG.md for v0.47.0 [skip ci]


### Features
- **worktree**: Poimen removes the worktree and closes the terminals of a finished worker (#1556) (#1559)
- **mcp**: A worktree start needs no confirmation, in the caller's own space and in any other (#1554) (#1557)


## [0.46.0] — 2026-12-01

### Documentation
- Update CHANGELOG.md for v0.46.0 [skip ci]


### Features
- **worktree**: New worktrees are created below .worktrees/ of the repository (#1555)
- **worktree**: New worktrees are created below .worktrees/ of the repository (#1555) (#1558)


## [0.45.0] — 2026-12-01

### Documentation
- **readme**: Align the summary with the repository description (#1550) (#1551)
- **site**: Guide pages and screenshots for the space panel, pane editor and agent scripts (#1552) (#1553)
- Update CHANGELOG.md for v0.45.0 [skip ci]


### Features
- **file-preview**: Edit and save a text file in the preview tab (#1337) (#1536)
- **files**: List, search and watch the files of a pane root (#1401) (#1539)
- **pane-editor**: Editor tab per pane with file tree, read-only (#1402) (#1540)
- **space-panel**: File tree of the active space with git status (#1425) (#1541)
- **pane-editor**: Quick open in the files of the pane root (#1403) (#1542)
- **terminal-view**: File links open the pane editor (#1404) (#1543)
- **pane-editor**: File tabs, editing and close guard in the pane editor (#1406) (#1544)
- **pane-editor**: Change marks, agent bar and one writer view per file (#1405) (#1546)
- **space-panel**: File and folder context menu (#1426) (#1545)
- **pane-editor**: Restore open files and tree state per pane (#1407) (#1547)
- **mcp**: A worker in a worktree opens in the calling space, not in a new space (#1515) (#1548)


## [0.44.0] — 2026-11-30

### Documentation
- **adr**: Space panel on the right beside the pane editor (#1423) (#1529)
- **adr**: Edit files in poimen with CodeMirror 6 (#1336) (#1535)
- Update CHANGELOG.md for v0.44.0 [skip ci]


### Features
- **onboarding**: Reopen the setup from the palette and the Help menu (#1445) (#1522)
- **harness**: Opencode as a built-in harness (#1518) (#1521)
- **onboarding**: Opencode in the agent step and a notifications step (#1497) (#1524)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: CSV and TSV as a table (#1334) (#1527)
- **file-preview**: Tab title is the file name with a file type icon (#1466) (#1528)
- **space-panel**: Right panel with toggle, width and sections (#1424) (#1530)
- **space-panel**: Changes and pull request checks sections (#1427) (#1531)
- **file-preview**: Show images (#1331) (#1526)
- **changes**: Image diff side by side and as a swipe (#1332) (#1532)


## [0.43.0] — 2026-11-30

### Bug Fixes
- **mcp**: Stop_terminal close needs no force for an exited terminal (#1499) (#1502)


### Documentation
- Update CHANGELOG.md for v0.43.0 [skip ci]


### Features
- **scripts**: List the agent scripts of a space in a Scripts tab (#1093) (#1490)
- **scripts**: Create and edit agent scripts in the Scripts tab (#1315) (#1501)
- **onboarding**: First-run setup steps (#1443) (#1500)
- **tabs**: Working spinner in the tab header (#1505) (#1506)


## [0.42.0] — 2026-11-30

### Bug Fixes
- End test servers before their directories are removed (#1479) (#1482)


### Documentation
- **adr**: First-run setup without network calls (#1442) (#1492)
- Update CHANGELOG.md for v0.42.0 [skip ci]


### Features
- **sidebar**: New space and New worktree space from the space menu and the palette (#1429) (#1474)
- **ui**: State icons for pull requests, issues and activity in app-icon (#1430) (#1475)
- **sidebar**: Color mark per repository on the space card (#1433) (#1477)
- **sidebar**: Pull request chips as state icons tinted by checks (#1431) (#1481)
- **server**: A space keeps its linked issue and shows it as an issue chip (#1478) (#1483)
- **settings**: Host the settings tab on hx-settings-view with the current pages (#1412) (#1489)
- **sidebar**: Agent glyphs and a working spinner in pane rows (#1432) (#1488)
- **app**: Start page when there are no spaces (#1444) (#1491)
- **settings**: Use the helix Appearance page with schemes, terminal fonts and sounds as extra sections (#1413) (#1493)
- **settings**: Register the Workspace pages as declarative items and custom pages (#1414) (#1494)
- **settings**: Register the Backend pages as declarative items and custom pages (#1415) (#1495)


### Refactoring
- **settings**: Move Export & import to General and remove the old category list and search (#1416) (#1496)


## [0.41.0] — 2026-11-29

### Documentation
- Update CHANGELOG.md for v0.41.0 [skip ci]


### Features
- **grant**: A grant can cover worktree starts and the grant dialog shows it (#1451) (#1459)
- **server**: Grants survive a poimen-server restart within their duration (#1453) (#1461)
- **mcp**: Start_agent with worktree inside a grant needs no dialog and its space joins the grant (#1452) (#1462)
- **mcp**: A lost grant refuses with grant_lost and raises an attention on the lead run (#1454) (#1463)
- **mcp**: Prompt_agent to a group: `@idle`, `@<kind>`, `@all` in the caller's space (#1348) (#1473)
- **mcp**: A dispatch id per assignment, report_done refuses a stale one (#1347) (#1472)


## [0.40.1] — 2026-11-28

### Documentation
- **mcp**: Neutral run wording in list_runs, wait_any, record_run and their docs (#1457)
- Update CHANGELOG.md for v0.40.1 [skip ci]


## [0.40.0] — 2026-11-27

### Documentation
- Poimen as the host of delivery runs and their events (#1410) (#1421)
- Update CHANGELOG.md for v0.40.0 [skip ci]


### Features
- **events**: Poimen-server and its terminals use the per-user event directory (#1408) (#1418)


## [0.39.0] — 2026-11-27

### Bug Fixes
- **test**: CodeQL js/incomplete-multi-character-sanitization in input-usage.spec.ts (#1393) (#1395)


### Documentation
- Update CHANGELOG.md for v0.39.0 [skip ci]


### Features
- **ui**: Size classes for app-dialog-shell from the Helix dialog tokens (#1394) (#1399)


## [0.38.1] — 2026-11-26

### Documentation
- Project style guide on the Helix base guide, UI rules moved out of AGENTS.md (#1366) (#1392)
- Update CHANGELOG.md for v0.38.1 [skip ci]


### Refactoring
- **ui**: Every select on hx-select in an hx-field (#1361) (#1386)
- **ui**: Inputs and textareas on hx-input in an hx-field with hint and error (#1362) (#1387)
- **ui**: Palette and picker rows on hx-list-row (#1363) (#1388)
- **ui**: Remaining raw buttons and progress bars on hx-button and hx-progress-bar (#1364) (#1389)
- **styles**: Font sizes on the type scale, no control look or raw colors in component styles (#1365) (#1390)


## [0.38.0] — 2026-11-26

### Bug Fixes
- **demo**: Answer schedules_list in the demo backend (#1310) (#1311)
- **e2e**: Answer schedules_list and schedules_alerts in the fake backend (#1318) (#1319)
- **server**: The tab of a scheduled run closes when its command ends (#1305) (#1307)
- **tabs**: Monograms in capitals, a shell with a program status keeps the shell icon (#1314) (#1320)
- **console**: Detach while the palette is busy, so the palette task test no longer hangs (#1355) (#1356)


### Documentation
- **adr**: Triggered runs of agent scripts (#1095) (#1296)
- **adr**: Accept ADR 0020 (#1095) (#1306)
- **adr**: MCP 2026-07-28 and its extensions (#1299) (#1304)
- Update CHANGELOG.md for v0.38.0 [skip ci]


### Features
- **server**: Scheduled task modes (#1000) (#1297)
- **notifications**: Failed and skipped scheduled runs in the notification center (#1308) (#1312)
- **ui**: Status bar hint for active schedules and the stop-server warning (#1309) (#1313)


## [0.37.0] — 2026-11-25

### Bug Fixes
- Three test files still leave temp directories behind (#1282) (#1290)
- **test**: Retry a fake server script that is briefly Text file busy (#1291)


### Documentation
- Update CHANGELOG.md for v0.37.0 [skip ci]


### Features
- **console**: Start poimen-server when none runs (#1171) (#1283)
- **console**: Poimen space and poimen tab commands (#1172) (#1285)
- **tui**: Branch, dirty, sync and pr tokens in the sidebar (#1174) (#1287)
- **tui**: Reload config.json while the TUI runs (#1175) (#1288)
- **console**: Reach a remote machine's server with --machine (#1176) (#1289)


## [0.36.1] — 2026-11-24

### Bug Fixes
- **tests**: Remove test directories when the test ends (#1280)
- **tests**: Expect the protocol of this tree from the last release (#1280)


### Documentation
- **agents**: Point to the test directory rule in AGENTS.md (#1280)
- **agents**: Shorten the tests.md pointer to fit the AGENTS.md limit (#1280)
- Update CHANGELOG.md for v0.36.1 [skip ci]


## [0.36.0] — 2026-11-24

### Documentation
- **adr**: Scoped write grant and lead runs for orchestration (#1208) (#1272)
- **mcp**: Guide and tool descriptions for orchestration (#1214) (#1279)
- Update CHANGELOG.md for v0.36.0 [skip ci]


### Features
- **mcp**: Create_space and list_repositories (#1209) (#1274)
- **server**: Scoped write grant for a lead agent (#1211) (#1276)
- **mcp**: Record and resume the run of a lead agent (#1212) (#1277)
- **app**: Overview of a lead run across repositories (#1213) (#1278)
- **notifications**: A webhook or command when an agent is blocked or done (#1017) (#1271)


## [0.35.0] — 2026-11-24

### Bug Fixes
- **ci**: Renovate targets the default branch again and ignores .agents/ (#1253) (#1255)
- **settings**: Settings page forms span the whole window on wide screens (#1262) (#1267)


### Documentation
- **adr**: Script environment for runs (#748) (#1269)
- Update CHANGELOG.md for v0.35.0 [skip ci]


### Features
- Run events show text, fall back to reason (#622) (#1260)
- **deliver**: Start a deliver loop from the app (#746) (#1263)
- **mcp**: Start_shell runs a command in a shell pane (#1181) (#1264)
- **mcp**: Stop_terminal interrupts or closes a terminal (#1183) (#1265)
- **mcp**: Write_terminal types into an existing terminal (#1184) (#1266)
- **client**: Run a harness session in a pane and report its end (#744) (#1261)
- **deliver**: Show the terminal of a running task (#745) (#1268)
- **console**: Poimen session run command (#1257) (#1270)


## [0.34.0] — 2026-11-23

### Bug Fixes
- Text cannot be copied from the history of an ended terminal (#1233) (#1249)
- Release/next is red (ci) (#1251) (#1252)
- Logout ends all terminals, server and hosts share the app's systemd scope (#1231) (#1247)


### Documentation
- Update CHANGELOG.md for v0.34.0 [skip ci]


### Features
- **app**: Read-only file preview tab (#1004) (#1220)
- **machines**: Open a remote space in VS Code Remote-SSH or Zed (#1005) (#1222)
- **prompts**: Saved prompts and commands (#1007) (#1223)
- **settings**: Ghostty theme by name and Kitty colors (#1008) (#1224)
- **settings**: Record a shortcut in the settings view (#1009) (#1225)
- **palette**: Tabs per source in the command palette (#1099) (#1226)
- **server**: Do not hibernate an agent whose terminal has a prompt draft in the app (#1163) (#1227)
- **tabs**: Icon per agent kind on pane tabs (#1215) (#1228)
- **project**: Environment variables for setup, teardown and task commands, and wait for setup (#992) (#1219)
- **palette**: Package.json scripts as detected palette entries (#1216) (#1241)
- **palette**: Skills of the repository as palette entries (#1217) (#1245)
- **settings**: Hide detected palette sources and entries (#1218) (#1246)
- **server**: Resume the agent session of a terminal whose host is gone (#1232) (#1248)


### Security
- **ci**: Renovate targets release/next and groups security updates (#1242) (#1243)


## [0.33.0] — 2026-11-22

### Bug Fixes
- **server**: A reattach restores kitty keyboard flags and hyperlinks (#974) (#1188)
- **pane-dialog**: The New pane types as a list of selectable rows (#1185) (#1193)
- **packaging**: The poimen-cli package installs poimen-server and its PTY host (#1177) (#1191)
- Release/next is red (ci) (#1197) (#1198)


### Documentation
- **site**: Add the features of 2026-11-21 to the guide (#1179) (#1192)
- Update CHANGELOG.md for v0.33.0 [skip ci]


### Features
- **server**: Memory per terminal tree in the terminal list (#971) (#1187)
- **server**: Interactive output first, a tail for overflowing observers (#976) (#1189)
- **server**: Terminal history log on disk (ADR, format, writer) (#973) (#1199)
- **server**: History checkpoints and a rebuild without gap (#1194) (#1200)
- **server**: Read-only ended terminal from the history after a reboot (#1195) (#1201)
- **server**: TerminalHistory setting and log cleanup (#1196) (#1202)


### Performance
- **terminal-view**: Keep hidden terminal views for a short time (#978) (#1190)


## [0.32.1] — 2026-11-22

### Bug Fixes
- **server**: Do not hibernate an agent with typed input or a prompt draft (#988) (#1164)
- **status-bar**: Do not clip the popovers of the status items (#1168) (#1169)


### Documentation
- **agents**: A prompt start of Copilot CLI in an untrusted folder (#989) (#1166)
- Update CHANGELOG.md for v0.32.1 [skip ci]


## [0.32.0] — 2026-11-21

### Bug Fixes
- **tabs**: Show a silent agent as a hollow status dot with the time in the tooltip (#1149) (#1159)


### Documentation
- Update CHANGELOG.md for v0.32.0 [skip ci]


### Features
- **agents**: Resume an earlier session of a space (#986) (#1147)
- **github**: Notify when the checks of a space's pull request finish (#995) (#1150)
- **changes**: Create a pull request with a drafted title and body (#996) (#1151)
- **github**: Agent action Resolve conflicts (#998) (#1155)
- **github**: Failed check log in the pull request detail (#999) (#1157)
- **mcp**: List_runs can be filtered and bounded, get_events returns the events after a seq (#1142) (#1158)
- **protocol**: OSC 7501 done with a warning (tone=warning) (#1152) (#1160)
- **mcp**: Get_terminal shows where an agent status came from and its last changes (#1153) (#1161)
- **mcp**: Read_terminal returns the last lines of any terminal as text (#1154) (#1162)


## [0.31.0] — 2026-11-21

### Bug Fixes
- **demo**: Drop the removed sidebarLayout setting from the demo and its spec (#1140)


### Documentation
- **site**: New screenshots from a demo backend (#1109) (#1138)
- Update CHANGELOG.md for v0.31.0 [skip ci]


### Features
- **attention**: An agent that finishes while the user is away is unread (#1030) (#1124)
- **attention**: The unread mark has its own color (#1031) (#1126)
- **tabs**: Tabs shrink before the strip scrolls and the active tab stays visible (#1032) (#1127)
- **tabs**: Icons for the tab kinds (#1033) (#1128)
- **status-bar**: The status bar gives way in steps on a narrow window (#1034) (#1129)
- **sidebar**: Rename a terminal inline in the tree (#1035) (#1130)
- **changes**: Sections and actions per file in the file list (#1036) (#1131)
- **changes**: Large diffs load on demand (#1037) (#1132)
- **jump-palette**: Age and match context on a row (#1038) (#1133)
- **ui**: Toasts for passing results and failed writes (#1040) (#1135)
- **ui**: Loading states by duration and reduced motion (#1041) (#1136)
- **sidebar**: New pane in a space with a type choice instead of a path (#1049) (#1137)


### Refactoring
- **sidebar**: Replace the tree view with the cards view (#1111) (#1139)


## [0.30.0] — 2026-11-21

### Bug Fixes
- Error status of a terminal is never reset (e.g. by clear) (#1110) (#1120)
- A terminal with a living program is not marked silent (#1119) (#1123)


### Documentation
- **agents**: Test rules with a revert criterion (#1019) (#1113)
- Update CHANGELOG.md for v0.30.0 [skip ci]


### Features
- **icon**: Pi on gold as the app icon (#1121) (#1122)


## [0.29.0] — 2026-11-20

### Bug Fixes
- **sidebar**: Hint "restart for new host" on the second line instead of a hollow dot (#1098) (#1100)


### Documentation
- **skills**: A lead skill for the start, wait, read, report loop (#983) (#1107)
- **site**: Rewrite the guide by task (#1087) (#1108)
- Update CHANGELOG.md for v0.29.0 [skip ci]


### Features
- **mcp**: Wait_agent and read_agent tools (#979) (#1101)
- **mcp**: Start_agent in a new task worktree (#981) (#1103)
- **sidebar**: Show which agent started which (#982) (#1104)
- **mcp**: A started agent reports its result to the agent that started it (#980) (#1105)
- **flow**: Show agents started by an agent (#1088) (#1106)


## [0.28.1] — 2026-11-20

### Bug Fixes
- **sidebar**: Clearer separation, details block, small chips and a left bar for ringing cards (#1085)
- **sidebar**: Origin icon first, fold chevron at the right end, info icon for the details (#1085)
- **sidebar**: Details toggle in the header, smaller gaps, room beside the origin icon (#1085)
- **sidebar**: The filter text is as small as the rows (#1085)
- **sidebar**: Info icon left of the fold chevron, linked worktree cards not indented, machine cards aligned (#1085)


### Documentation
- Update CHANGELOG.md for v0.28.1 [skip ci]


## [0.28.0] — 2026-11-20

### Bug Fixes
- **machines**: Reconnect at once after wake and network return (#1011) (#1071)
- **ui**: A card button keeps its focus ring after the action it opened was cancelled (#1072) (#1078)
- The first row of a space card sits too close to the header line (#1079) (#1082)
- **machines**: Wake tests wait for the offline state, ssh_mux logs no user id (#1083)
- **machines**: The second retry of the wake tests waits for the offline state too (#1083)


### Documentation
- Run the ratchets alone and first, not with the full suite (#1065)
- Update CHANGELOG.md for v0.28.0 [skip ci]


### Features
- **app**: Keep the machine awake while agents work (#987) (#1063)
- **changes**: Generate a commit message (#997) (#1067)
- **app**: Open a path in an external editor (#1002) (#1068)
- **terminal-view**: File path links open the external editor (#1003) (#1069)
- **tabs**: Ctrl+Tab switches tabs in most-recently-used order (#1006) (#1070)
- **machines**: Ssh failures say what to run (#1014) (#1077)
- **sidebar**: Origin symbol on the space cards (this computer, machine) (#1074) (#1080)


### Performance
- **machines**: Reuse one SSH connection per machine (#1012) (#1076)


### Refactoring
- **sidebar**: Spread the header of the space cards (path, branch, actions) (#1075) (#1081)


## [0.27.0] — 2026-11-20

### Bug Fixes
- **server**: Server.json survives a power loss and a damaged file is kept (#967) (#1055)
- **pty-host**: Closing a terminal ends its whole process tree (#968) (#1056)


### Documentation
- Update CHANGELOG.md for v0.27.0 [skip ci]


### Features
- **server**: Log file for the server and the PTY hosts (#966) (#1053)
- **console**: Poimen doctor and a local diagnostics bundle (#972) (#1059)
- **hooks**: Permission requests and failed turns from Claude Code and Copilot CLI (#984) (#1060)


## [0.26.0] — 2026-11-20

### Bug Fixes
- **site**: Vite 6.4.6 for VitePress closes the Dependabot alerts of the site (#942) (#943)
- **deps**: Renovate config uses the dependencyDashboard object (#1047) (#1048)


### Documentation
- Update CHANGELOG.md for v0.26.0 [skip ci]


### Features
- **sidebar**: Cards layout with one card per space (sidebar.layout: cards) (#934) (#1042)
- **sidebar**: Attention and space states on the cards (#935) (#1043)
- **sidebar**: Worktree grouping, pins, sort, filter and drag and drop in the cards layout (#936) (#1044)
- **sidebar**: Keyboard navigation and ARIA of the cards layout (#937) (#1045)
- **sidebar**: Cards for the spaces of remote machines (#938) (#1046)


### Refactoring
- **shell**: HxActivityBar replaces the activity bar (#929) (#945)
- **shell**: HxAppShell and HxAppToolbar replace the layout, the resizer and the toolbar (#930) (#1026)
- **status-bar**: HxStatusBar and hx-status-item replace the status bar markup (#931) (#1027)
- **updater**: Own HX_UPDATE_BACKEND and update item on hx-status-item (#932) (#1028)


## [0.25.0] — 2026-11-19

### Bug Fixes
- **ci**: Pr-checks to GravionLabs/ci v1.16.0, the retarget action of v1.15.0 is gone (#920)


### Documentation
- ADR 0014 hibernation of idle agents (#901) (#916)
- Update CHANGELOG.md for v0.25.0 [skip ci]


### Features
- **status-bar**: Claude rate limits from the provider's usage endpoint (#784) (#913)
- **sidebar**: Token totals per agent pane and per space from its transcript (#895) (#914)
- **deliver**: Tokens per run in the Runs view (#896) (#921)
- **server**: Time of the last agent report and of the last status change per terminal (#897) (#915)
- **harness**: ResumeArgs and exitInput for claude and copilot (#902) (#917)
- **server**: Hibernate a done agent after agents.hibernateAfter (#903) (#923)
- **server**: Resume a hibernated agent on the first controller attach (#904) (#924)
- **terminal-view**: Dropped files type their quoted paths (#905) (#918)
- **terminal-view**: A pasted image is written to a temp file and its path typed (#906) (#925)
- **terminal-view**: Inline images through @xterm/addon-image (#907) (#919)
- **server**: Silent mark after agents.silentAfter minutes of working without a report (#898) (#922)
- **app**: Silent mark with duration on rows and tab, one notification entry (#899) (#926)
- **tui**: Silent mark in the TUI sidebar (#900) (#933)


## [0.24.2] — 2026-11-18

### Bug Fixes
- **deps**: Renovate opens its pull requests against the default branch (#911)


### Documentation
- Update CHANGELOG.md for v0.24.2 [skip ci]


## [0.24.1] — 2026-11-18

### Documentation
- Update CHANGELOG.md for v0.24.1 [skip ci]


## [0.24.0] — 2026-11-17

### Bug Fixes
- **ui**: Rows and headers are vertically centered (#852) (#878)
- **ui**: Undefined color tokens drop borders and error colors (#856) (#882)
- **github**: The pull request detail shows unstyled close, link and run badge buttons (#857) (#883)
- **github**: Icon buttons outside list rows are invisible until hover (#858) (#884)
- **ui**: Agent status colors differ between views (#859) (#885)
- **updater**: A second Dock icon on macOS after an update (#866) (#891)


### Documentation
- **adr**: Install poimen-server on a machine from the app after a confirmation (#864) (#889)
- Update CHANGELOG.md for v0.24.0 [skip ci]


### Features
- **ui**: Button, tag and field rules on helix-ui (#844) (#867)
- **settings**: The Server page shows hooks and MCP per agent with clear actions (#845) (#871)
- **settings**: Layout editors align their fields in columns (#846) (#872)
- **settings**: The remaining settings pages use the shared controls (#847) (#873)
- **dialogs**: One dialog shell with focus, primary and danger buttons (#848) (#874)
- **shell**: Actions and information are distinguishable in sidebar, status bar, notifications and space overview (#849) (#875)
- **views**: Button hierarchy in the GitHub, Runs and Changes views and the bottom panel (#850) (#876)
- **ui**: Loading states, reasons for disabled actions and one close icon (#853) (#879)
- **github**: Milestone rows and the pulls table work in a narrow window (#854) (#880)
- **settings**: One page for layouts instead of "New space layout" and "Layouts" (#855) (#881)
- **machines**: Add, edit and remove a machine on the Machines page (#861) (#886)
- **machines**: Visible Check and Reconnect and a guided check after adding (#862) (#887)
- **machines**: Pick a host from the SSH config (#863) (#888)
- **machines**: Install or update poimen-server on a machine after a confirmation (#865) (#890)


### Refactoring
- **ui**: One context menu instead of five (#851) (#877)


## [0.23.0] — 2026-11-17

### Documentation
- Update CHANGELOG.md for v0.23.0 [skip ci]


### Features
- **mcp**: Start and prompt agents with confirmation outside the own space (#615) (#841)


## [0.22.0] — 2026-11-16

### Bug Fixes
- **console**: The TUI tests no longer take the controller they check (#832) (#838)


### Documentation
- Update CHANGELOG.md for v0.22.0 [skip ci]


### Features
- **server**: Build every tab of a layout, tabs with a parent (#655) (#833)
- **settings**: Layouts and Templates pages with the visual layout editor (#610) (#835)
- **sidebar**: Child tabs below their parent tab in the spaces tree (#656) (#837)
- **app**: Layout tabs open in editor groups by their place (#657) (#840)


## [0.21.0] — 2026-11-16

### Documentation
- Update CHANGELOG.md for v0.21.0 [skip ci]


### Features
- **server**: Read the OSC 7501 root status of a terminal (#681) (#827)
- **app**: Show OSC 7501 message, progress, blocked kind and error (#682) (#829)
- **server**: Answer the OSC 7501 detection query (#683) (#830)
- **server**: Keep OSC 7501 child records per terminal (#684) (#831)


## [0.20.1] — 2026-11-15

### Bug Fixes
- **release**: The macOS notarization fails and the Windows signing blocks every release (#826) (#825)


### Documentation
- Update CHANGELOG.md for v0.20.1 [skip ci]


## [0.20.0] — 2026-11-15

### Bug Fixes
- **release**: Format release.yml with prettier (#672) (#799)
- **hooks**: The hooks offer proposes Gemini when Gemini CLI is not installed (#769) (#810)
- **sidebar**: The app and the TUI sort names differently (#770) (#811)
- **sidebar**: The focus after Close Space ignores the sort keys and worktree grouping (#767) (#813)
- **deliver**: A release gate for the human keeps the linked session blocked (#752) (#814)
- **bottom-panel**: The Events tab keeps switching its source run (#801) (#815)
- **events**: The Events tab shows the active run, newest first (#779) (#817)
- **settings**: Form fields have different sizes and misaligned labels (#772) (#824)


### Documentation
- **adr**: Named layouts referenced by templates (#608) (#802)
- **adr**: MCP server for agent sessions (#612) (#804)
- **adr**: Take the Paperclip plugin spec into ADR 0007 (#786) (#787)
- **protocol**: The Start agent dialog also offers the harnesses of the registry (#768) (#812)
- Update CHANGELOG.md for v0.20.0 [skip ci]


### Features
- **bundle**: Sign and notarize the macOS bundle on release (#45) (#773)
- **github**: Start a task from the issues tree (#239) (#775)
- **github**: Review, draft and close actions on a pull request (#338) (#776)
- **github**: Merge a pull request, re-run failed checks and edit reviewers, labels and assignees (#339) (#789)
- **github**: Fix failing checks of a pull request with an agent (#238) (#792)
- **github**: Edit an issue from its detail pane (#340) (#793)
- **github**: Create, edit and close milestones (#343) (#790)
- **github**: Create issues and sub-issues and change the parent (#341) (#794)
- **github**: Multi-select and bulk actions in the issues tree (#795)
- **agents**: Opt-in classic Claude Code renderer in poimen terminals (#501) (#777)
- **settings**: Polish the Spaces page (#580) (#796)
- **bundle**: Authenticode-signed Windows installer and executables (#672) (#798)
- **settings**: Export and import settings as JSON (#581) (#797)
- **mcp**: Poimen mcp with read-only tools (#805)
- **deliver**: Runs view grouped by subject with a run timeline (#584) (#807)
- **settings**: Named layouts in the config, templates refer to them by name (#609) (#803)
- **mcp**: Install poimen mcp next to the agent hooks (#614) (#808)
- **deliver**: Keep every run of an open milestone (#687) (#816)
- **deliver**: Expandable milestone overview with issue states (#585) (#818)
- **events**: Skipped tasks folded into one row (#781) (#819)
- **deliver**: Keep the earlier runs of a shown subject (#783) (#820)
- **deliver**: Notification-center entries for run attentions open the Runs view (#806) (#821)
- **events**: Runs grouped by subject with all events of a milestone (#780) (#822)
- **deliver**: One card per subject in the Deliver view (#782) (#823)


### Refactoring
- **backend**: Remove the herdr backend (#788)


## [0.19.0] — 2026-11-15

### Bug Fixes
- **github**: Current milestone for names and insert numbers (#738) (#739)
- **server**: Umlauts are garbled when copying in a poimen terminal (no UTF-8 locale) (#741)
- **settings**: Spaces between the parts of the Backend and Agents list rows (#749) (#750)
- **ci**: Format renovate.json5 with Prettier (#765) (#766)
- **status-bar**: Make the update popover opaque and closable (#732) (#764)


### Documentation
- **site**: Screenshots of a Flow run with subagents and skills (#733)
- Update CHANGELOG.md for v0.19.0 [skip ci]


### Features
- **notifications**: Sound when an agent is blocked or done (#724) (#734)
- **sidebar**: Mark an agent as unread (#725) (#735)
- **sidebar**: Sort spaces by name with the sidebar.sort setting (#753)
- **console**: The TUI sidebar follows sidebar.sort (#754)
- **sidebar**: Worktrees below the space of their repository (#709) (#755)
- **server**: Support further agent harness types (#731) (#751)
- **sidebar**: Pin spaces to the top (#710) (#756)
- **sidebar**: The branch token hides the default branch (#711) (#757)
- **sidebar**: Sort spaces by attention and by recent activity (#712) (#758)
- **terminal-view**: Search in screen and scrollback (#714) (#759)
- **sidebar**: Priority order of the Agents section (#722) (#760)
- **app**: Jump palette for agents and spaces (#723) (#761)
- **console**: Worktrees below the space of their repository in the TUI (#726) (#762)


### Security
- **ci**: Renovate, Dependabot alerts, secret scanning and CodeQL (#729) (#763)


## [0.18.0] — 2026-11-14

### Bug Fixes
- **terminal-view**: Unfocused split pane follows its container (#702)
- **sidebar**: Align the space's second line and use the border color for splitters (#686)
- **sidebar**: Import the renamed snapshot and spaces-store modules in sidebar-lines.spec (#704) (#705)


### Documentation
- Update CHANGELOG.md for v0.18.0 [skip ci]


### Features
- **remote**: Machines in the settings and an SSH connection per machine (#279) (#688)
- **remote**: Machine check for prerequisites (#281) (#690)
- **server**: Repo.ensure and worktree.create for remote tasks (#282) (#691)
- **sidebar**: Remote machines and their spaces in the sidebar (#280) (#694)
- **events**: Progress events of remote runs in the Deliver panel and Events tab (#692) (#696)
- **tasks**: Start a task on a remote machine (#283) (#695)
- **tasks**: Clean up merged task worktrees on a remote machine (#284) (#697)
- **sidebar**: Actions and agent features on remote spaces (#693) (#699)
- **server**: Agent flow and transcripts of remote panes (#698) (#700)


### Refactoring
- **app**: Backend-neutral snapshot wire shape and model (#586) (#701)


## [0.17.0] — 2026-11-12

### Bug Fixes
- Split panes show no divider between terminals (#654) (#658)
- **ui**: Make split pane divider visible (#665) (#666)
- **notify**: UI freezes after hours because waiting OS notifications poll on the main thread (#676) (#677)


### Documentation
- Update CHANGELOG.md for v0.17.0 [skip ci]


### Features
- **pty-host**: Poimen-pty-host binary with the host protocol and output ring (#602) (#659)
- **server**: Start terminals in PTY hosts and read them as a client (#603) (#660)
- **server**: Adopt running PTY hosts after a server update or crash (#604) (#662)
- **app**: Show terminals on an older host version with a restart (#606) (#663)
- **sidebar**: Path in the first line, branch and git status in the second line of a space (#667) (#670)
- **bottom-panel**: Resizable columns in the Events tab, wider task column (#673) (#675)


### Refactoring
- **bundle**: PATH hook with native NSIS commands instead of PowerShell (#671) (#674)


## [0.16.0] — 2026-11-11

### Bug Fixes
- **server**: Stdio test sets Config.home after #511 and #278 met on release/next (#634)
- **flow**: Keep the arrows between sequential skills while a subagent runs (#626) (#643)
- **release**: Fill the nfpm variables before packaging the Linux CLI (#649)
- **console**: Wait for the split of the preset tab in the palette test (#649)


### Documentation
- Update CHANGELOG.md for v0.16.0 [skip ci]


### Features
- **cli**: Poimen attach for one terminal full screen (#176) (#627)
- **cli**: Poimen CLI to list and steer terminals and agents (#175) (#631)
- **server**: Stdio mode and Linux musl release builds of poimen-server (#630)
- **server**: Space.create applies the resolved layout with a trust handshake (#633)
- **protocol**: Client kinds on the event subscription (#512) (#636)
- **tui**: Poimen opens the TUI with sidebar, one pane and a prefix key (#515) (#637)
- **tui**: Tabs and splits with prefix keys (#516) (#639)
- **tui**: Attention marks and notifications, app has priority (#518) (#641)
- **tui**: Command palette, project entries and task start (#517) (#640)
- **flow**: Larger zoom controls and layout direction in the Flow panel (#625) (#642)
- **agents**: Run title and picker show subject, current task and progress (#632) (#644)
- **app**: Tabs and layout from the server (#513) (#646)
- **server**: Space.apply_layout for rebuild and presets on the poimen backend (#645) (#648)
- **app**: Split panes in a terminal tab (#514) (#647)


## [0.15.1] — 2026-11-09

### Bug Fixes
- **release**: Set the released version for every poimen crate in Cargo.lock (#620)


### Documentation
- Update CHANGELOG.md for v0.15.1 [skip ci]


## [0.15.0] — 2026-11-09

### Bug Fixes
- **server**: Print usage for --help and reject unknown arguments (#400) (#595)
- **spaces**: Spaces keep their directory and layout after a server restart (#579) (#598)
- **terminal**: Claude Code's classic renderer overdraws its output (#502) (#617)
- **agents**: Pane status stays working while a deliver loop it started is running (#540) (#619)


### Documentation
- **adr**: Record the herdr maintenance rule in ADR 0006 (#591)
- **adr**: Record remote machines over poimen-server via SSH (#277) (#594)
- Renumber the PTY host ADR to 0009, update ROADMAP for M13 to M16
- **adr**: Split_id and tab.move in ADR 0006 (#510)
- ROADMAP after the refinement of #510
- PTY host split into M014.1, decisions in ADR 0009 (#574)
- ROADMAP after the refinement of #502 and #540
- ROADMAP after merging #548 into #585 and rescoping #499
- ROADMAP with the PBIs of #582 and #583
- Update CHANGELOG.md for v0.15.0 [skip ci]


### Features
- **release**: RC builds install side by side as Poimen RC (#590) (#599)
- **server**: Tabs and split tree per space (#510) (#618)


### Refactoring
- **core**: Add the poimen-core crate with project, trust, templates, remote and layout (#508) (#596)
- **core**: Git, worktree, github and task start in poimen-core (#509) (#597)


## [0.14.0] — 2026-11-08

### Bug Fixes
- **server**: Ignore a broken pipe in the hook test helper (#527) (#546)
- **panes**: A renamed agent pane shows its name (#539) (#577)


### Documentation
- **adr**: Plugin system with sandboxed worker and view contexts (#550) (#551)
- **adr**: Terminal ownership in a stable PTY host (#573)
- Update CHANGELOG.md for v0.14.0 [skip ci]


### Features
- **sidebar**: Reorder spaces by drag and drop (#555) (#569)
- **sidebar**: Reorder tabs of a space by drag and drop (#556) (#571)
- **deliver**: Reducer and panel read the agent-events core (#576)


### Refactoring
- **ci**: Pages.yml uses the ci VitePress workflow (#568) (#578)


## [0.13.0] — 2026-11-08

### Bug Fixes
- **backend**: Offer a confirmed restart of an outdated poimen-server (#500) (#560)
- **deliver**: Panel shows a running loop as finished after one PBI session ended (#537) (#565)
- **deliver**: Delivered entries link to the pull request, never the issue (#538) (#566)


### Documentation
- **release**: Run the RC test beside the release PR (#482) (#536)
- Update CHANGELOG.md for v0.13.0 [skip ci]


### Features
- **github**: Sub-pages with a left navigation and a shared repository filter (#529)
- **github**: Readable density, status badges and grouped rows (#335) (#531)
- **github**: Pull request detail pane (#336) (#532)
- **github**: Issue detail pane (#337) (#533)
- **github**: Inbox sub-page with what needs me (#344) (#534)
- **settings**: Agent actions for issues and pull requests in the config (#345) (#535)
- **github**: Run agent actions at the repository root (#541)
- **github**: Run agent actions in a worktree (#347) (#542)
- **github**: Review agent action with diff-only mode and posting on GitHub (#545)
- **github**: Badge for running agent actions on issues and PRs (#348) (#547)
- **explorer**: Open a terminal in a folder (#489) (#552)
- **explorer**: Fetch or pull a repository and fetch all repositories below a folder (#490) (#557)
- **spaces**: Space overview as an editor tab from the space row (#492) (#558)
- **spaces**: Configuration section in the space overview (#493) (#559)
- **sidebar**: Split the space row into two lines (#521) (#561)
- **deliver**: Deliver panel reads progress events instead of status.json (#480) (#562)
- **agents**: Events tab in the bottom panel (#481) (#563)
- **templates**: Create the default space template and layout on the first start (#526) (#564)


## [0.12.0] — 2026-11-08

### Bug Fixes
- **release**: One version for the app and the poimen-* crates, label the status bar versions (#477) (#479)
- **terminal**: Tell xterm.js a Windows emulated stream is ConPTY (#455) (#478)
- **server**: Create the Windows ConPTY in pass-through mode (#455) (#484)
- **agents**: Hooks read the payload without waiting for EOF and log failed reports (#485) (#494)
- **agents**: Retry the transcript watch of a new session after /clear (#486) (#495)
- **panel**: Name Claude Code and GitHub Copilot CLI in the Flow and Output empty states (#496)
- **build**: Raise the initial bundle warning budget to 1.6 MB (#497) (#498)
- **terminal**: Let xterm.js handle the wheel on an emulated stream (#503)
- **release**: Bundle no rpm for a pre-release on Linux (#505) (#506)
- **templates**: Add a default space template for directories no template matches (#524) (#525)
- **server**: Ignore a broken pipe in the hook test helper (#527) (#528)


### Documentation
- **adr**: Poimen console with herdr scope next to the app (#172) (#507)
- Update CHANGELOG.md for v0.12.0 [skip ci]


### Features
- **deliver**: Deliver panel with live progress of running deliver loops (#439) (#475)
- **release**: SHA256SUMS and build provenance for the installers (#522) (#523)


## [0.11.0] — 2026-11-06

### Bug Fixes
- Replace the updater signing key (#459) (#460)
- **settings**: Accept the notification row token (#473) (#474)


### Documentation
- Manual acceptance checklist per OS and package (#461)
- **site**: Screenshot of the Flow tab (#264) (#470)
- Update CHANGELOG.md for v0.11.0 [skip ci]


### Features
- **sidebar**: Latest agent notification text per space (#251) (#440)
- **project**: Teardown before worktree cleanup and on demand (#257) (#442)
- **project**: Custom commands and presets in the command palette (#258) (#447)
- **status-bar**: Claude usage 5h, 7d, 1d and 1m from tamias (#359) (#449)
- **settings**: Terminal and UI font family and size on the Appearance page (#361) (#451)
- **spaces**: Rename a space (#370) (#452)
- **server**: Tokens per terminal via terminal.report_tokens and a report CLI (#438) (#463)
- **spaces**: Space templates per directory with agent and layout (#464)
- **spaces**: Match space templates by GitHub owner or Azure DevOps project (#445) (#465)
- **settings**: Spaces page to edit space templates (#446) (#466)
- **explorer**: Filter the directories by name (#467)
- **agents**: Token usage per node in the flow view (#454) (#468)
- **terminal**: Larger default terminal font on Windows (#456) (#469)


### Refactoring
- **tasks**: Task modes start agents through the harness registry (#349) (#448)


## [0.10.0] — 2026-11-06

### Bug Fixes
- **github**: Balance braces in branch pull request query (#354) (#388)
- **spaces**: Give feedback when creating a space opens an existing one (#355) (#389)
- **spaces**: Show closing state and avoid disconnect flash (#356) (#390)
- **settings**: Stack notification checkboxes (#360) (#391)
- **notify**: Taskbar icon notification count keeps growing (#371) (#393)
- **tabs**: Overflowing tabs cannot be reached with the mouse (#376) (#394)
- **build**: Pnpm tauri dev cannot determine which binary to run (#392) (#395)
- **spaces**: A space in a parent directory swallows new spaces of its repositories (#397) (#398)
- **backend**: Report the agent and its session of a terminal (#401) (#402)
- **agents**: The poimen backend never reports done (#406) (#413)
- **ui**: Name the active backend in user-facing text (#407) (#414)
- **backend**: Remove the unused ensure_poimen_server command (#409) (#418)
- **agents**: Offer only hook-reporting agent kinds on the poimen backend (#420)
- **spaces**: A task space without terminals is not found on the poimen backend (#411) (#421)
- **backend**: Stage poimen-server out of the AppImage mount (#424)
- **agents**: Agent arguments are quoted for the terminal's shell (#426) (#434)
- **backend**: Offer the hooks again when they go missing (#427) (#435)
- **docs**: README describes both backends and all platforms (#428) (#436)
- **backend**: Hooks status does not stage the server (#429) (#437)


### Documentation
- **roadmap**: Add ROADMAP.md with the plan for M10 to M13 (#351)
- **roadmap**: Update ROADMAP.md for M10 to M14 (#373) (#374)
- Correct stale statements about the poimen backend (#408) (#415)
- Update CHANGELOG.md for v0.10.0 [skip ci]


### Features
- **server**: Poimen-server with PTY sessions and socket API (#151) (#363)
- **server**: Headless terminal state and attach snapshot (#152) (#364)
- **backend**: Poimen backend in the app (#153) (#365)
- **agents**: Agent status from Claude Code hooks (#154) (#366)
- **agents**: Agent status from GitHub Copilot CLI hooks (#155) (#367)
- **agents**: Start an agent and send a prompt on the poimen backend (#156) (#368)
- **server**: Answer terminal queries while no app is attached (#369)
- **tasks**: Issue picker dialog (#189) (#372)
- **tasks**: Create the worktree for an issue (#375)
- **tasks**: Start a task in a new space (#191) (#377)
- **tasks**: Clean up merged task worktrees (#192) (#378)
- **tasks**: Start a task from an issue link in a terminal (#193) (#379)
- **github**: Worktree for a pull request (#236) (#380)
- **changes**: Diff of a worktree against its base (#242) (#381)
- **changes**: Changes tab with file list and CodeMirror merge view (#243) (#382)
- **changes**: Syntax highlighting in the diff (#244) (#383)
- **changes**: Line comments sent to the agent as one prompt (#245) (#384)
- **changes**: Show review findings as comments in the diff (#246) (#385)
- **changes**: Stage, commit and push from the Changes tab (#247) (#386)
- **settings**: Color scheme on the Appearance page (#350) (#399)
- **icon**: Terminal panel around the crook in the app icon (#403) (#404)
- **backend**: Poimen as the default backend (#173) (#405)
- **server**: Local sockets via interprocess (named pipes on Windows) (#412) (#419)
- **server**: Run the poimen backend on Windows (#416) (#422)


### Refactoring
- **backend**: Backend trait over the herdr client (#150) (#362)


## [0.9.0] — 2026-11-04

### Documentation
- Update CHANGELOG.md for v0.9.0 [skip ci]


### Features
- **status-bar**: Help and update link on the far right, items separated by | (#326)
- **project**: Run the setup command in a new space (#328)
- **project**: Task modes per repository (#329)


## [0.8.0] — 2026-11-04

### Bug Fixes
- **app**: Hide console windows of child processes on Windows (#319)


### Documentation
- Name milestones M<n> while open (#323)
- Update CHANGELOG.md for v0.8.0 [skip ci]


### Features
- **tasks**: Task modes in the settings (#304)
- **github**: Shared gh client with repository detection and cache (#306)
- **github**: Pull request view with checks and review state (#231) (#307)
- **github**: Issues tree over native sub-issues with linked PRs (#308)
- **github**: Current milestone with progress (#233) (#309)
- **agents**: Harness registry for Claude Code and Copilot CLI with model choice (#311)
- **sidebar**: Dirty state and ahead/behind next to the branch (#312)
- **project**: .poimen/config.json with layout, setup, teardown, commands and presets (#313)
- **sidebar**: Linked pull request with checks per space (#314)
- **project**: Trust a repository before running its commands (#315)
- **settings**: Split the settings view into categories with a tree and search (#316)
- **app**: Auto-update via tauri-plugin-updater (#320)
- **github**: Recognize M<n> milestone titles for the current milestone (#322)


### Refactoring
- **plugins**: Remove the herdr plugin integration and the plugin-based deliver board (#310)


## [0.7.1] — 2026-11-04

### Bug Fixes
- **docs**: Correct close-space and palette placement wording (#302) (#303)


### Documentation
- Describe the 0.6.1 changes in README and site features (#298) (#299)
- Update CHANGELOG.md for v0.7.1 [skip ci]


## [0.7.0] — 2026-11-04

### Bug Fixes
- **command-palette**: Popup is centred on the window instead of the terminal (#292) (#297)


### Documentation
- **site**: Stop publishing the ADRs on the site (#289) (#291)
- Update CHANGELOG.md for v0.7.0 [skip ci]


### Features
- **sidebar**: Close a space with an icon left of the chevron (#290) (#295)
- **prompt-bar**: Show the prompt bar only in read-only agent tabs (#293) (#296)


## [0.6.0] — 2026-11-04

### Bug Fixes
- **app**: Build on Windows and talk to herdr over its named pipe (#218) (#220)
- **settings**: Add explorer folders on Windows (#221) (#222)
- **agents**: Hide the blue drag handle at the end of flow edges (#219) (#225)
- **terminal**: Map mouse cells onto the herdr frame grid (#166) (#253)
- **app**: Find herdr on the Windows PATH (#267) (#269)
- Release review 0.6.0 findings (Windows paths, notification wording, docs) (#268) (#271)


### Documentation
- **site**: Landing page with downloads and installation guide on GitHub Pages (#216) (#261)
- **adr**: GitHub views and agent harnesses native in poimen (#229) (#263)
- **site**: Real screenshots of sidebar, tabs and color schemes (#216) (#266)
- Update CHANGELOG.md for v0.6.0 [skip ci]


### Features
- **agents**: Flow tab and subagent views for GitHub Copilot CLI panes (#219) (#224)
- **notify**: Attention ring and unread badges (#28) (#227)
- **notify**: System notification that jumps to the tab (#29) (#228)
- **notify**: Dock badge with the waiting count (#30) (#240)
- **notify**: Notification center view with recent agent status changes (#31) (#241)
- **agents**: Send a prompt without focusing the terminal (#34) (#262)
- **sidebar**: Close a space (#270) (#275)
- **status-bar**: Keyboard shortcuts overview (#272) (#276)
- **sidebar**: Group the context menu by plugin (#273) (#285)
- **notifications**: Send done notifications once and add switches to the settings view (#286) (#287)
- **command-palette**: Compact JetBrains-style popup (#274) (#288)


## [0.5.0] — 2026-11-03

### Bug Fixes
- **agents**: Draw the connections of the flow view (#199) (#200)
- **app**: Clear a failed herdr start once herdr connects and resolve one herdr binary (#213) (#214)


### Documentation
- **adr**: Own terminal backend without herdr (#149) (#158)
- **adr**: Native views for herdr plugins (#42) (#165)
- **adr**: Leaving herdr for native plugin views (#187) (#194)
- Update CHANGELOG.md for v0.5.0 [skip ci]


### Features
- **plugins**: Command palette over plugin actions (#39) (#160)
- **plugins**: Plugin actions in menus and the pane context menu (#40) (#162)
- **plugins**: Plugin panes open as tabs (#41) (#164)
- **deliver**: Native deliver board panel (#43) (#167)
- **agents**: Output panel with live subagent transcripts (#102) (#168)
- **agents**: Flow graph of runs, skill calls and subagents (#104) (#178)
- **agents**: Set the bottom panel apart from the editor panes (#195) (#197)
- **agents**: Open the flow of a pane as an editor tab (#196) (#198)
- **agents**: Status bar button to show the closed output panel (#201) (#202)
- **sidebar**: Frame the sidebar like the bottom panel (#203) (#204)
- **editor**: Frame the editor area like the sidebar and panel (#205) (#206)
- **sidebar**: Frame the activity bar like the other surfaces (#207) (#208)
- **agents**: Icon toolbar and minimap swap in the flow view (#209) (#210)
- **app**: Start the herdr server automatically when it is not running (#211) (#212)


## [0.4.0] — 2026-11-02

### Bug Fixes
- **terminal**: Ctrl+click does not open links on Linux and Windows (#91) (#92)
- **layout**: Tab header and terminal follow the light theme (#93) (#95)
- **activity-bar**: Draw the view icons as inline svgs (#129) (#130)
- **settings**: Selected color scheme is unreadable in dark schemes (#139) (#143)
- **settings**: Do not add an explorer root twice under another spelling (#157)


### Documentation
- **adr**: ADR 0002 color schemes (#124)
- Update CHANGELOG.md for v0.4.0 [skip ci]


### Features
- **tabs**: Split editor groups (#23) (#103)
- **layout**: Restore tabs and layout on restart (#105)
- **app**: Menu bar and editable keyboard shortcuts (#106)
- **panes**: New terminal, split and close pane from the UI (#32) (#107)
- **agents**: Start an agent in a pane and rename agents and panes (#108)
- **terminal**: Copy and paste in terminal tabs (#35) (#109)
- **terminal**: Clickable links open in the system browser (#36) (#119)
- **sidebar**: Configurable rows of the spaces tree (sidebar.rows) (#121)
- **spaces**: Create a space from a directory (#98) (#122)
- **explorer**: Directory tree view in the activity bar (#99) (#123)
- **terminal**: Full ANSI palette, selection and cursor colors in xterm (#125)
- **spaces**: Configurable pane layout for a new space (#100) (#126)
- **explorer**: Create a space from a directory in the explorer (#101) (#127)
- **theme**: Color scheme registry with the herdr schemes and chrome derived from the palette (#128)
- **theme**: Light/dark pair in colorSchema follows the theme setting (#114) (#131)
- **theme**: ColorSchema "herdr" follows the herdr theme (#132)
- **theme**: User color schemes from WezTerm TOML files (#135)
- **settings**: Full Ghostty palette over the color scheme (#136)
- **settings**: Settings view with color scheme picker and live preview (#137)
- **sidebar**: Split layout with an Agents view and a toggle in the Spaces header (#138)
- **sidebar**: Splitter between Spaces and Agents in the split layout (#140) (#145)
- **settings**: Manage the explorer roots in the settings view (#141) (#144)
- **settings**: Edit the pane layout of a new space in the settings view (#142) (#146)


## [0.3.0] — 2026-11-02

### Bug Fixes
- **sidebar**: Compact rows and herdr-style info in the spaces tree (#67) (#68)
- **sidebar**: Show herdr label for terminal rows, widen tree indent (#72)
- **sidebar**: Uneven row heights, duplicated agent title (#73) (#74)
- **app**: Titles Spaces and Poimen, tab header with workspace, clearer active row (#75) (#78)
- **terminal**: Keep padding off the element xterm fits into (#83)
- **terminal**: Mouse clicks do not reach the pane application in input mode (#81) (#84)
- **terminal**: Open http(s) links in the terminal output in the default browser (#88) (#90)


### Documentation
- Update CHANGELOG.md for v0.3.0 [skip ci]


### Features
- **layout**: Poimen and herdr version in the status bar (#76) (#79)
- **tabs**: Input mode by default when no other client controls the pane (#77) (#82)
- **layout**: Flat mode button instead of a switch in the status bar (#86)
- **layout**: Theme button in the toolbar (light, dark, system) (#87) (#89)


## [0.2.0] — 2026-11-02

### Bug Fixes
- **sidebar**: Report a second click or Enter on the same row (#60) (#61)
- **terminal**: Propagate the size after a font change (#62) (#63)


### Documentation
- Update CHANGELOG.md for v0.2.0 [skip ci]


### Features
- **layout**: Activity bar, resizable sidebar and main area (#54)
- **sidebar**: Spaces tree with agents and terminals (#20) (#56)
- **tabs**: Editor tabs for open panes (#21) (#57)
- **layout**: Status bar with connection, waiting agents and active tab (#22) (#58)
- **settings**: Settings file with theme and terminal font (#27) (#59)


## [0.1.0] — 2026-11-02

### Documentation
- **adr**: Frontend stack Angular 22 and helix-ui (#17) (#48)
- Update CHANGELOG.md for v0.1.0 [skip ci]


### Features
- **app**: Add poimen app icon (#25) (#47)


### Refactoring
- **app**: Move the spike UI to Angular and helix-ui (#18) (#49)



