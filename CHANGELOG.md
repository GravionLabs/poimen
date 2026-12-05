# Changelog

All notable changes to GravionLabs/poimen are documented here.
Versioning follows [Semantic Versioning](https://semver.org/).

---

## [0.52.0] — 2026-12-05

### Bug Fixes
- Claude and Copilot agent icons read as feather and compass, not as agents (#1684) (#1685)
- **tui**: Mouse motion over the console types no characters (#1449) (#1686)
- **server**: Previous-release expects the protocol of v0.51.0 (#1687) (#1688)
- Release/next is red (ci) (#1690) (#1691)


### Documentation
- **adr**: Azure DevOps access and source roots (#1378) (#1677)


### Features
- **app**: Restart an outdated poimen-server automatically when no terminal is lost (#1293) (#1679)
- **worktree**: Copy listed ignored files into a new task worktree (#1379) (#1681)


## [0.51.0] — 2026-12-05

### Bug Fixes
- **demo**: Answer skill_stubs_plan in the demo backend (#1651) (#1652)


### Documentation
- **adr**: Multi-repo task spaces and repository groups (#1435) (#1642)
- **agent**: Start agents in a multi-repo space with all repositories in reach (#1438) (#1648)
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
- **worktree**: New worktrees are created below .worktrees/ of the repository (#1555)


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


### Refactoring
- **pane-editor**: File tabs, editing and close guard in the pane editor (#1406) (#1544)


## [0.44.0] — 2026-11-30

### Bug Fixes
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)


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


### Security
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)
- **file-preview**: Mermaid diagrams in rendered Markdown (#1333) (#1525)


## [0.43.0] — 2026-11-30

### Bug Fixes
- **scripts**: Dim a hidden script's title with the secondary severity (#1315)
- **mcp**: Stop_terminal close needs no force for an exited terminal (#1499) (#1502)


### Documentation
- Update CHANGELOG.md for v0.43.0 [skip ci]


### Features
- **scripts**: List the agent scripts of a space in a Scripts tab (#1093) (#1490)
- **scripts**: Create and edit agent scripts in the Scripts tab (#1315) (#1501)
- **scripts**: Create and edit agent scripts in the Scripts tab (#1315)
- **onboarding**: First-run setup steps (#1443) (#1500)
- **tabs**: Working spinner in the tab header (#1505) (#1506)


## [0.42.0] — 2026-11-30

### Bug Fixes
- **ui**: Derive the loader duration from the transition token (#1430)
- **sidebar**: Use the radius token for the repository mark (#1433)
- **sidebar**: Check icon and opaque pull request chip for contrast in every scheme (#1431)
- **sidebar**: Paint the pull request chip on its container, not on the button (#1431)
- End test servers before their directories are removed (#1479) (#1482)
- **settings**: A page fills the row of its custom item
- **app**: Start page follows the UI style guide (#1444)
- **settings**: Keep poimen's theme and font rows on the helix Appearance page


### Documentation
- **adr**: First-run setup without network calls (#1442) (#1492)
- **adr**: First-run setup without network calls (#1442)
- **adr**: Decide how the setup agent choice and Not now take effect (#1442)
- Update CHANGELOG.md for v0.42.0 [skip ci]


### Features
- **sidebar**: New space and New worktree space from the space menu and the palette (#1429) (#1474)
- **sidebar**: New space and New worktree space from the space menu and the palette (#1429)
- **ui**: State icons for pull requests, issues and activity in app-icon (#1430) (#1475)
- **ui**: State icons for pull requests, issues and activity in app-icon (#1430)
- **sidebar**: Color mark per repository on the space card (#1433) (#1477)
- **sidebar**: Color mark per repository on the space card (#1433)
- **sidebar**: Pull request chips as state icons tinted by checks (#1431) (#1481)
- **sidebar**: Pull request chips as state icons tinted by checks (#1431)
- **server**: A space keeps its linked issue and shows it as an issue chip (#1478) (#1483)
- **server**: A space keeps its linked issue and shows it as an issue chip (#1478)
- **settings**: Host the settings tab on hx-settings-view with the current pages (#1412) (#1489)
- **settings**: Host the settings tab on hx-settings-view with the current pages
- **sidebar**: Agent glyphs and a working spinner in pane rows (#1432) (#1488)
- **sidebar**: Agent glyphs and a working spinner in pane rows (#1432)
- **app**: Start page when there are no spaces (#1444) (#1491)
- **app**: Start page when there are no spaces (#1444)
- **settings**: Use the helix Appearance page with schemes, terminal fonts and sounds as extra sections (#1413) (#1493)
- **settings**: Use the helix Appearance page with schemes, terminal fonts and sounds as extra sections
- **settings**: Register the Workspace pages as declarative items and custom pages (#1414) (#1494)
- **settings**: Register the Backend pages as declarative items and custom pages (#1415) (#1495)


### Refactoring
- **settings**: Move Export & import to General and remove the old category list and search (#1416) (#1496)


## [0.41.0] — 2026-11-29

### Bug Fixes
- **server**: Refuse grant changes once the shutdown wrote the state file (#1453)
- **mcp**: A covered worktree start asks when it reuses a worktree that is not the grant's (#1452)
- **mcp**: Keep own-space writes free under a lost grant (#1454)
- **mcp**: A group prompt targets only hook agents, by their hook kind (#1348)


### Documentation
- Update CHANGELOG.md for v0.41.0 [skip ci]


### Features
- **grant**: A grant can cover worktree starts and the grant dialog shows it (#1451) (#1459)
- **server**: Grants survive a poimen-server restart within their duration (#1453) (#1461)
- **server**: Grants survive a poimen-server restart within their duration (#1453)
- **mcp**: Start_agent with worktree inside a grant needs no dialog and its space joins the grant (#1452) (#1462)
- **mcp**: Start_agent with worktree inside a grant needs no dialog and its space joins the grant (#1452)
- **mcp**: A lost grant refuses with grant_lost and raises an attention on the lead run (#1454) (#1463)
- **mcp**: A lost grant refuses with grant_lost and raises an attention on the lead run (#1454)
- **mcp**: Prompt_agent to a group: `@idle`, `@<kind>`, `@all` in the caller's space (#1348) (#1473)
- **mcp**: Prompt_agent to a group: @idle, @<kind>, @all in the caller's space (#1348)
- **mcp**: A dispatch id per assignment, report_done refuses a stale one (#1347) (#1472)


## [0.40.1] — 2026-11-28

### Documentation
- **mcp**: Neutral run wording in list_runs, wait_any, record_run and their docs (#1457)
- Update CHANGELOG.md for v0.40.1 [skip ci]


## [0.40.0] — 2026-11-27

### Bug Fixes
- **deliver**: Serialize the left-open tasks of a run as leftOpen (#1408)


### Documentation
- Poimen as the host of delivery runs and their events (#1410) (#1421)
- Poimen as the host of delivery runs and their events (#1410)
- Link the skills ADR by commit (#1410)
- Update CHANGELOG.md for v0.40.0 [skip ci]


### Features
- **events**: Poimen-server and its terminals use the per-user event directory (#1408) (#1418)
- **events**: Use the per-user event directory (#1408)


## [0.39.0] — 2026-11-27

### Bug Fixes
- **test**: CodeQL js/incomplete-multi-character-sanitization in input-usage.spec.ts (#1393) (#1395)


### Documentation
- Update CHANGELOG.md for v0.39.0 [skip ci]


### Features
- **ui**: Size classes for app-dialog-shell from the Helix dialog tokens (#1394) (#1399)


## [0.38.1] — 2026-11-26

### Documentation
- **site**: Screenshots of the restyled views in light and dark (#1365)
- Project style guide on the Helix base guide, UI rules moved out of AGENTS.md (#1366) (#1392)
- Update CHANGELOG.md for v0.38.1 [skip ci]


### Refactoring
- **ui**: Every select on hx-select in an hx-field (#1361) (#1386)
- **ui**: Inputs and textareas on hx-input in an hx-field with hint and error (#1362) (#1387)
- **ui**: Palette and picker rows on hx-list-row (#1363) (#1388)
- **ui**: Remaining raw buttons and progress bars on hx-button and hx-progress-bar (#1364) (#1389)
- **styles**: Font sizes on the type scale, no control look or raw colors in component styles (#1365) (#1390)
- **styles**: Font sizes on the type scale, no control look or raw colors in component styles (#1365)


## [0.38.0] — 2026-11-26

### Bug Fixes
- **server**: One space for runs due at once, the login-shell PATH for scheduled commands (#1000)
- **server**: Read the login-shell PATH before the scheduler takes the lock (#1000)
- **demo**: Answer schedules_list in the demo backend (#1310) (#1311)
- **demo**: Answer schedules_alerts in the demo backend
- **e2e**: Answer schedules_list and schedules_alerts in the fake backend (#1318) (#1319)
- **server**: The tab of a scheduled run closes when its command ends (#1305) (#1307)
- **server**: Keep the tab of a scheduled run after its command ends (#1305)
- **console**: Keep the pane of an exited terminal when its stream ends (#1305)
- **console**: Attach a resumed terminal anew in the TUI (#1305)
- **tabs**: Monograms in capitals, a shell with a program status keeps the shell icon (#1314) (#1320)
- **tabs**: Monograms in capitals, a shell with a program status keeps the shell icon (#1314)
- **tabs**: Fit capital monograms in the badge, keep the demo's agent badges (#1314)
- **console**: Detach while the palette is busy, so the palette task test no longer hangs (#1355) (#1356)


### Documentation
- **adr**: Triggered runs of agent scripts (#1095) (#1296)
- **adr**: Record triggered runs of agent scripts (#1095)
- **adr**: Tighten the limits and scope of triggered runs (#1095)
- **adr**: Close the remaining review notes on triggered runs (#1095)
- **notifications**: Correct the path of the schedule alerts
- Schedule notes after the status bar hint (#1309)
- **adr**: Accept ADR 0020 (#1095) (#1306)
- **adr**: MCP 2026-07-28 and its extensions (#1299) (#1304)
- Update CHANGELOG.md for v0.38.0 [skip ci]


### Features
- **server**: Scheduled task modes (#1000) (#1297)
- **server**: Scheduled task modes (#1000)
- **notifications**: Failed and skipped scheduled runs in the notification center (#1308) (#1312)
- **notifications**: Failed and skipped scheduled runs in the notification center
- **ui**: Status bar hint for active schedules and the stop-server warning (#1309) (#1313)
- **ui**: Status bar hint for active schedules and the stop-server warning (#1309)


## [0.37.0] — 2026-11-25

### Bug Fixes
- **tui**: Wait for gh on a channel, not a sleep loop (#1174)
- Three test files still leave temp directories behind (#1282) (#1290)
- **test**: Retry a fake server script that is briefly Text file busy (#1291)


### Documentation
- Update CHANGELOG.md for v0.37.0 [skip ci]


### Features
- **console**: Start poimen-server when none runs (#1171) (#1283)
- **console**: Poimen space and poimen tab commands (#1172) (#1285)
- **tui**: Branch, dirty, sync and pr tokens in the sidebar (#1174) (#1287)
- **tui**: Branch, dirty, sync and pr tokens in the sidebar (#1174)
- **tui**: Reload config.json while the TUI runs (#1175) (#1288)
- **tui**: Reload config.json while the TUI runs (#1175)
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

### Bug Fixes
- **server**: E2e fake backend answers agent_grants; previous-release expects the protocol step (#1211)
- **mcp**: Record_run writes only to the caller's repository, caps the plan (#1212)
- **notifications**: Instant import only where the test runs (#1017)
- **demo**: Answer agent_grants in the demo backend (#1017)


### Documentation
- **adr**: Scoped write grant and lead runs for orchestration (#1208) (#1272)
- **adr**: Scoped write grant and lead runs for orchestration (#1208)
- **adr**: Address review of ADR 0018 (#1208)
- **mcp**: Guide and tool descriptions for orchestration (#1214) (#1279)
- **mcp**: Guide and tool descriptions for orchestration (#1214)
- **mcp**: Max_agents is required in request_grant (#1214)
- Update CHANGELOG.md for v0.36.0 [skip ci]


### Features
- **mcp**: Create_space and list_repositories (#1209) (#1274)
- **server**: Scoped write grant for a lead agent (#1211) (#1276)
- **server**: Scoped write grant for a lead agent (#1211)
- **mcp**: Record and resume the run of a lead agent (#1212) (#1277)
- **mcp**: Record and resume the run of a lead agent (#1212)
- **app**: Overview of a lead run across repositories (#1213) (#1278)
- **notifications**: A webhook or command when an agent is blocked or done (#1017) (#1271)
- **notifications**: A webhook or command when an agent is blocked or done (#1017)


## [0.35.0] — 2026-11-24

### Bug Fixes
- **ci**: Renovate targets the default branch again and ignores .agents/ (#1253) (#1255)
- **mcp**: Start_shell test polls without a real-time sleep (#1181)
- **settings**: Settings page forms span the whole window on wide screens (#1262) (#1267)
- **settings**: Cap the settings page width (#1262)
- **settings**: Use literal page widths, no undefined custom properties (#1262)
- **console**: Close the terminal of a Started that arrives with the signal (#1257)


### Documentation
- **adr**: Script environment for runs (#748) (#1269)
- **adr**: Script environment for runs (#748)
- **adr**: State the CLI as proposed and split the remote cases (#748)
- Update CHANGELOG.md for v0.35.0 [skip ci]


### Features
- Run events show text, fall back to reason (#622) (#1260)
- **deliver**: Start a deliver loop from the app (#746) (#1263)
- **mcp**: Start_shell runs a command in a shell pane (#1181) (#1264)
- **mcp**: Start_shell runs a command in a shell pane (#1181)
- **mcp**: Stop_terminal interrupts or closes a terminal (#1183) (#1265)
- **mcp**: Write_terminal types into an existing terminal (#1184) (#1266)
- **client**: Run a harness session in a pane and report its end (#744) (#1261)
- **client**: Run a harness session in a pane and report its end (#744)
- **deliver**: Show the terminal of a running task (#745) (#1268)
- **console**: Poimen session run command (#1257) (#1270)
- **console**: Poimen session run command (#1257)


## [0.34.0] — 2026-11-23

### Bug Fixes
- **settings**: Refuse a shortcut reset while another action has the default (#1009)
- **palette**: Keep focus in the input on a tab click (#1099)
- **app**: Order a draft restore against set on the same lock (#1163)
- **tabs**: Derive a monogram for any agent kind without one (#1215)
- **palette**: Skip detected scripts whose name has a control character (#1216)
- **palette**: Isolate the detected-run test directories and answer detected_entries in the e2e fake (#1216)
- **ci**: BaseBranchPatterns, the renamed Renovate option (#1242)
- **palette**: Shift+Delete hides the highlighted detected entry (#1218)
- **server**: Revive the stream before the new host starts; failed start ends the resume (#1232)
- Text cannot be copied from the history of an ended terminal (#1233) (#1249)
- **terminal**: Copy from the history of an ended terminal (#1233)
- Release/next is red (ci) (#1251) (#1252)
- Logout ends all terminals, server and hosts share the app's systemd scope (#1231) (#1247)
- **server**: Start poimen-server in its own systemd scope so logout keeps terminals (#1231)


### Documentation
- Update CHANGELOG.md for v0.34.0 [skip ci]


### Features
- **app**: Read-only file preview tab (#1004) (#1220)
- **machines**: Open a remote space in VS Code Remote-SSH or Zed (#1005) (#1222)
- **machines**: Open a remote space in VS Code Remote-SSH or Zed (#1005)
- **machines**: Disable remote Open in editor for an editor without remote support (#1005)
- **prompts**: Saved prompts and commands (#1007) (#1223)
- **settings**: Ghostty theme by name and Kitty colors (#1008) (#1224)
- **settings**: Record a shortcut in the settings view (#1009) (#1225)
- **settings**: Record a shortcut in the settings view (#1009)
- **palette**: Tabs per source in the command palette (#1099) (#1226)
- **palette**: Tabs per source in the command palette (#1099)
- **server**: Do not hibernate an agent whose terminal has a prompt draft in the app (#1163) (#1227)
- **server**: Do not hibernate an agent whose terminal has a prompt draft in the app (#1163)
- **tabs**: Icon per agent kind on pane tabs (#1215) (#1228)
- **tabs**: Icon per agent kind on pane tabs (#1215)
- **project**: Environment variables for setup, teardown and task commands, and wait for setup (#992) (#1219)
- **palette**: Package.json scripts as detected palette entries (#1216) (#1241)
- **palette**: Package.json scripts as detected palette entries (#1216)
- **palette**: Skills of the repository as palette entries (#1217) (#1245)
- **palette**: Skills of the repository as palette entries (#1217)
- **settings**: Hide detected palette sources and entries (#1218) (#1246)
- **settings**: Hide detected palette sources and entries (#1218)
- **server**: Resume the agent session of a terminal whose host is gone (#1232) (#1248)
- **server**: Resume the agent session of a terminal whose host is gone (#1232)


### Security
- **ci**: Renovate targets release/next and groups security updates (#1242) (#1243)


## [0.33.0] — 2026-11-22

### Bug Fixes
- **server**: A reattach restores kitty keyboard flags and hyperlinks (#974) (#1188)
- **terminal-view**: Focus a kept view when it shows again, one layout per split tab (#978)
- **pane-dialog**: The New pane types as a list of selectable rows (#1185) (#1193)
- **pane-dialog**: The New pane types as a list of selectable rows (#1185)
- **pane-dialog**: Double click is handled on the row, not the hidden radio (#1185)
- **packaging**: The poimen-cli package installs poimen-server and its PTY host (#1177) (#1191)
- Release/next is red (ci) (#1197) (#1198)
- **server**: Cut a torn history tail before appending (#973)
- **server**: Hide the icacls window on Windows (#973)
- **server**: Cut a torn history tail through a write handle on Windows (#973)
- **server**: History rebuild survives dropped records and torn output (#1194)
- **server**: Late output and a reset while off do not touch the history logs (#1196)


### Documentation
- **site**: Add the features of 2026-11-21 to the guide (#1179) (#1192)
- **server**: TerminalHistory setting and log cleanup (#1196) (#1202)
- Update CHANGELOG.md for v0.33.0 [skip ci]


### Features
- **server**: Memory per terminal tree in the terminal list (#971) (#1187)
- **server**: Memory per terminal tree in the terminal list (#971)
- **server**: Interactive output first, a tail for overflowing observers (#976) (#1189)
- **server**: Terminal history log on disk (ADR, format, writer) (#973) (#1199)
- **server**: Terminal history log on disk (ADR 0015, format, writer) (#973)
- **server**: History checkpoints and a rebuild without gap (#1194) (#1200)
- **server**: History checkpoints and a rebuild without gap (#1194)
- **server**: Read-only ended terminal from the history after a reboot (#1195) (#1201)
- **server**: TerminalHistory setting and log cleanup (#1196) (#1202)
- **server**: TerminalHistory setting and log cleanup (#1196)


### Performance
- **terminal-view**: Keep hidden terminal views for a short time (#978) (#1190)
- **terminal-view**: Keep hidden terminal views for a short time (#978)


## [0.32.1] — 2026-11-22

### Bug Fixes
- **server**: Do not hibernate an agent with typed input or a prompt draft (#988) (#1164)
- **status-bar**: Do not clip the popovers of the status items (#1168) (#1169)
- **status-bar**: Do not clip the popovers of the status items (#1168)


### Documentation
- **agents**: A prompt start of Copilot CLI in an untrusted folder (#989) (#1166)
- Update CHANGELOG.md for v0.32.1 [skip ci]


## [0.32.0] — 2026-11-21

### Bug Fixes
- **github**: Keep the pending state across a failed pull request read (#995)
- **tabs**: Show a silent agent as a hollow status dot with the time in the tooltip (#1149) (#1159)


### Documentation
- Update CHANGELOG.md for v0.32.0 [skip ci]


### Features
- **agents**: Resume an earlier session of a space (#986) (#1147)
- **github**: Notify when the checks of a space's pull request finish (#995) (#1150)
- **github**: Notify when the checks of a space's pull request finish (#995)
- **changes**: Create a pull request with a drafted title and body (#996) (#1151)
- **github**: Agent action Resolve conflicts (#998) (#1155)
- **github**: Failed check log in the pull request detail (#999) (#1157)
- **mcp**: List_runs can be filtered and bounded, get_events returns the events after a seq (#1142) (#1158)
- **protocol**: OSC 7501 done with a warning (tone=warning) (#1152) (#1160)
- **mcp**: Get_terminal shows where an agent status came from and its last changes (#1153) (#1161)
- **mcp**: Read_terminal returns the last lines of any terminal as text (#1154) (#1162)


## [0.31.0] — 2026-11-21

### Bug Fixes
- **attention**: Unread semibold and text on the tree space row (#1031)
- **status-bar**: Measure again when the content changes (#1034)
- **sidebar**: Show the sidebar when a rename starts outside it (#1035)
- **changes**: Ranges skip collapsed sections, keyboard focus shows row actions (#1036)
- **demo**: Drop the removed sidebarLayout setting from the demo and its spec (#1140)


### Documentation
- **sidebar**: Default workspace lines and card wording
- **site**: New screenshots from a demo backend (#1109) (#1138)
- Update CHANGELOG.md for v0.31.0 [skip ci]


### Features
- **attention**: An agent that finishes while the user is away is unread (#1030) (#1124)
- **attention**: An agent that finishes while the user is away is unread (#1030)
- **attention**: The unread mark has its own color (#1031) (#1126)
- **attention**: The unread mark has its own color (#1031)
- **tabs**: Tabs shrink before the strip scrolls and the active tab stays visible (#1032) (#1127)
- **tabs**: Icons for the tab kinds (#1033) (#1128)
- **status-bar**: The status bar gives way in steps on a narrow window (#1034) (#1129)
- **status-bar**: The status bar gives way in steps on a narrow window (#1034)
- **sidebar**: Rename a terminal inline in the tree (#1035) (#1130)
- **sidebar**: Rename a terminal inline in the tree (#1035)
- **changes**: Sections and actions per file in the file list (#1036) (#1131)
- **changes**: Sections and actions per file in the file list (#1036)
- **changes**: Large diffs load on demand (#1037) (#1132)
- **jump-palette**: Age and match context on a row (#1038) (#1133)
- **ui**: Toasts for passing results and failed writes (#1040) (#1135)
- **ui**: Toasts for passing results and failed writes (#1040)
- **ui**: Toast for copy results and error severity for failures (#1040)
- **ui**: Loading states by duration and reduced motion (#1041) (#1136)
- **ui**: Loading states by duration and reduced motion (#1041)
- **sidebar**: New pane in a space with a type choice instead of a path (#1049) (#1137)


### Refactoring
- **ui**: Drop the unused skipped step state (#1041)
- **sidebar**: Replace the tree view with the cards view (#1111) (#1139)
- **sidebar**: Replace the tree view with the cards view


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
- **mcp**: Close the new space when start_agent fails (#981)
- **sidebar**: Nest remote agents below their starter (#982)
- **mcp**: Report once on the server, wait for a hibernated starter (#980)
- **flow**: Forget started terminals when the pane changes (#1088)
- **sidebar**: Hint "restart for new host" on the second line instead of a hollow dot (#1098) (#1100)


### Documentation
- **skills**: A lead skill for the start, wait, read, report loop (#983) (#1107)
- **site**: Rewrite the guide by task (#1087) (#1108)
- Update CHANGELOG.md for v0.29.0 [skip ci]


### Features
- **mcp**: Wait_agent and read_agent tools (#979) (#1101)
- **mcp**: Start_agent in a new task worktree (#981) (#1103)
- **mcp**: Start_agent in a new task worktree (#981)
- **sidebar**: Show which agent started which (#982) (#1104)
- **sidebar**: Show which agent started which (#982)
- **mcp**: A started agent reports its result to the agent that started it (#980) (#1105)
- **mcp**: A started agent reports its result to the agent that started it (#980)
- **flow**: Show agents started by an agent (#1088) (#1106)
- **flow**: Show agents started by an agent (#1088)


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
- **server**: Announce the awake state to every declared subscription (#987)
- **changes**: Harden commit message generation (#997)
- **app**: Open in editor uses only new-side lines and keeps absolute finding paths (#1002)
- **app**: Keep the diff editor deferred and raise the initial bundle budget to 2.2 MB (#1002)
- **machines**: Reconnect at once after wake and network return (#1011) (#1071)
- **machines**: Reconnect at once after wake and network return (#1011)
- **machines**: Wait with park_timeout in the wake watcher (#1011)
- **machines**: Allow the unused dir check on non-unix targets (#1012)
- **machines**: Permission denied hint names ssh-add (#1014)
- **ui**: A card button keeps its focus ring after the action it opened was cancelled (#1072) (#1078)
- **sidebar**: Active row marker starts after the origin stripe (#1074)
- The first row of a space card sits too close to the header line (#1079) (#1082)
- **machines**: Wake tests wait for the offline state, ssh_mux logs no user id (#1083)
- **machines**: The second retry of the wake tests waits for the offline state too (#1083)


### Documentation
- Run the ratchets alone and first, not with the full suite (#1065)
- **machines**: Note the limits of the connection sharing (#1012)
- Update CHANGELOG.md for v0.28.0 [skip ci]


### Features
- **app**: Keep the machine awake while agents work (#987) (#1063)
- **app**: Keep the machine awake while agents work (#987)
- **changes**: Generate a commit message (#997) (#1067)
- **changes**: Generate a commit message (#997)
- **app**: Open a path in an external editor (#1002) (#1068)
- **app**: Open a path in an external editor (#1002)
- **terminal-view**: File path links open the external editor (#1003) (#1069)
- **tabs**: Ctrl+Tab switches tabs in most-recently-used order (#1006) (#1070)
- **machines**: Ssh failures say what to run (#1014) (#1077)
- **machines**: Ssh failures say what to run (#1014)
- **sidebar**: Origin symbol on the space cards (this computer, machine) (#1074) (#1080)
- **sidebar**: Origin symbol on the space cards (this computer, machine) (#1074)


### Performance
- **machines**: Reuse one SSH connection per machine (#1012) (#1076)
- **machines**: Reuse one SSH connection per machine (#1012)


### Refactoring
- **server**: Keep the awake announcement in awake.rs (#987)
- **sidebar**: Spread the header of the space cards (path, branch, actions) (#1075) (#1081)


## [0.27.0] — 2026-11-20

### Bug Fixes
- **server**: Server.json survives a power loss and a damaged file is kept (#967) (#1055)
- **server**: Server.json survives a power loss and a damaged file is kept (#967)
- **server**: Refuse to start when a damaged server.json cannot be moved aside (#967)
- **console**: List doctor in --help and scrub the report in the bundle (#972)
- **pty-host**: Closing a terminal ends its whole process tree (#968) (#1056)
- **pty-host**: Closing a terminal ends its whole process tree (#968)


### Documentation
- Update CHANGELOG.md for v0.27.0 [skip ci]


### Features
- **server**: Log file for the server and the PTY hosts (#966) (#1053)
- **console**: Poimen doctor and a local diagnostics bundle (#972) (#1059)
- **console**: Poimen doctor and a local diagnostics bundle (#972)
- **hooks**: Permission requests and failed turns from Claude Code and Copilot CLI (#984) (#1060)


## [0.26.0] — 2026-11-20

### Bug Fixes
- **site**: Vite 6.4.6 for VitePress closes the Dependabot alerts of the site (#942) (#943)
- **shell**: Bottom panel lives inside the framed content slot (#930)
- **sidebar**: Space on inner buttons, fold click keeps the tab stop, headers not selected (#937)
- **deps**: Renovate config uses the dependencyDashboard object (#1047) (#1048)


### Documentation
- Update CHANGELOG.md for v0.26.0 [skip ci]


### Features
- **sidebar**: Cards layout with one card per space (sidebar.layout: cards) (#934) (#1042)
- **sidebar**: Attention and space states on the cards (#935) (#1043)
- **sidebar**: Worktree grouping, pins, sort, filter and drag and drop in the cards layout (#936) (#1044)
- **sidebar**: Keyboard navigation and ARIA of the cards layout (#937) (#1045)
- **sidebar**: Keyboard navigation and ARIA of the cards layout (#937)
- **sidebar**: Cards for the spaces of remote machines (#938) (#1046)


### Refactoring
- **shell**: HxActivityBar replaces the activity bar (#929) (#945)
- **shell**: HxAppShell and HxAppToolbar replace the layout, the resizer and the toolbar (#930) (#1026)
- **shell**: HxAppShell and HxAppToolbar replace the layout, the resizer and the toolbar (#930)
- **status-bar**: HxStatusBar and hx-status-item replace the status bar markup (#931) (#1027)
- **updater**: Own HX_UPDATE_BACKEND and update item on hx-status-item (#932) (#1028)


## [0.25.0] — 2026-11-19

### Bug Fixes
- **ci**: Pr-checks to GravionLabs/ci v1.16.0, the retarget action of v1.15.0 is gone (#920)
- **sidebar**: Follow a machine's token totals again after it reconnects (#895)
- **server**: A repeated OSC report moves only reported_at without an event (#897)
- **server**: A resumed agent's next hibernation can be resumed again (#904)


### Documentation
- ADR 0014 hibernation of idle agents (#901) (#916)
- **protocol**: Drop a duplicated sentence (#898)
- Update CHANGELOG.md for v0.25.0 [skip ci]


### Features
- **status-bar**: Claude rate limits from the provider's usage endpoint (#784) (#913)
- **sidebar**: Token totals per agent pane and per space from its transcript (#895) (#914)
- **sidebar**: Token totals per agent pane and per space from its transcript (#895)
- **deliver**: Tokens per run in the Runs view (#896) (#921)
- **server**: Time of the last agent report and of the last status change per terminal (#897) (#915)
- **server**: Time of the last agent report and of the last status change per terminal
- **harness**: ResumeArgs and exitInput for claude and copilot (#902) (#917)
- **server**: Hibernate a done agent after agents.hibernateAfter (#903) (#923)
- **server**: Hibernate a done agent after agents.hibernateAfter (#903)
- **server**: Resume a hibernated agent on the first controller attach (#904) (#924)
- **server**: Resume a hibernated agent on the first controller attach (#904)
- **terminal-view**: Dropped files type their quoted paths (#905) (#918)
- **terminal-view**: A pasted image is written to a temp file and its path typed (#906) (#925)
- **terminal-view**: Inline images through @xterm/addon-image (#907) (#919)
- **server**: Silent mark after agents.silentAfter minutes of working without a report (#898) (#922)
- **server**: Silent mark after agents.silentAfter minutes of working without a report (#898)
- **app**: Silent mark with duration on rows and tab, one notification entry (#899) (#926)
- **app**: Silent mark with duration on rows and tab, one notification entry (#899)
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
- **dialogs**: Padding is not the backdrop; checkbox labels in a row
- **ui**: A pick the parent ignores leaves the menu closable (#851)
- **ui**: Rows and headers are vertically centered (#852) (#878)
- **ui**: Rows and headers are vertically centered (#852)
- **ui**: Keep section title spacing in the split sidebar (#852)
- **github**: Status bar text items truncate with an ellipsis (#854)
- **ui**: Undefined color tokens drop borders and error colors (#856) (#882)
- **ui**: Use defined color tokens for borders, errors and tones (#856)
- **ui**: Drop hex fallbacks of helix tokens, border of the panel footer (#856)
- **github**: The pull request detail shows unstyled close, link and run badge buttons (#857) (#883)
- **github**: Icon buttons outside list rows are invisible until hover (#858) (#884)
- **ui**: Agent status colors differ between views (#859) (#885)
- **machines**: Only the new server first on the PATH counts, clear a stale serverPath (#865)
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
- **dialogs**: One dialog shell with focus, primary and danger buttons
- **shell**: Actions and information are distinguishable in sidebar, status bar, notifications and space overview (#849) (#875)
- **views**: Button hierarchy in the GitHub, Runs and Changes views and the bottom panel (#850) (#876)
- **ui**: Loading states, reasons for disabled actions and one close icon (#853) (#879)
- **github**: Milestone rows and the pulls table work in a narrow window (#854) (#880)
- **github**: Milestone rows and the pulls table work in a narrow window (#854)
- **settings**: One page for layouts instead of "New space layout" and "Layouts" (#855) (#881)
- **machines**: Add, edit and remove a machine on the Machines page (#861) (#886)
- **machines**: Visible Check and Reconnect and a guided check after adding (#862) (#887)
- **machines**: Pick a host from the SSH config (#863) (#888)
- **machines**: Install or update poimen-server on a machine after a confirmation (#865) (#890)
- **machines**: Install or update poimen-server on a machine after a confirmation (#865)


### Refactoring
- **ui**: One context menu instead of five (#851) (#877)
- **ui**: One context menu instead of five (#851)


## [0.23.0] — 2026-11-17

### Bug Fixes
- **mcp**: Only apps that show confirmations are asked, ids are unguessable (#615)


### Documentation
- Update CHANGELOG.md for v0.23.0 [skip ci]


### Features
- **mcp**: Start and prompt agents with confirmation outside the own space (#615) (#841)
- **mcp**: Start and prompt agents with confirmation outside the own space (#615)


## [0.22.0] — 2026-11-16

### Bug Fixes
- **settings**: Never rewrite layouts the loader cannot read, explain a remote tab save (#610)
- **console**: The TUI tests no longer take the controller they check (#832) (#838)


### Documentation
- Update CHANGELOG.md for v0.22.0 [skip ci]


### Features
- **server**: Build every tab of a layout, tabs with a parent (#655) (#833)
- **server**: Build every tab of a layout, tabs with a parent (#655)
- **settings**: Layouts and Templates pages with the visual layout editor (#610) (#835)
- **settings**: Layouts and Templates pages with the visual layout editor (#610)
- **sidebar**: Child tabs below their parent tab in the spaces tree (#656) (#837)
- **app**: Layout tabs open in editor groups by their place (#657) (#840)


## [0.21.0] — 2026-11-16

### Bug Fixes
- **server**: Keep the OSC 7501 precedence across adoption, abort a report at ESC
- **console**: Show reported text as plain text in the TUI and poimen status (#682)
- **server**: Keep take_replies for tests only (#683)
- **server**: Gate the OSC 7501 test constant to unix (#683)


### Documentation
- Update CHANGELOG.md for v0.21.0 [skip ci]


### Features
- **server**: Read the OSC 7501 root status of a terminal (#681) (#827)
- **server**: Read the OSC 7501 root status of a terminal
- **app**: Show OSC 7501 message, progress, blocked kind and error (#682) (#829)
- **app**: Show OSC 7501 message, progress, blocked kind and error (#682)
- **server**: Answer the OSC 7501 detection query (#683) (#830)
- **server**: Answer the OSC 7501 detection query (#683)
- **server**: Keep OSC 7501 child records per terminal (#684) (#831)


## [0.20.1] — 2026-11-15

### Bug Fixes
- **release**: The macOS notarization fails and the Windows signing blocks every release (#826) (#825)
- **release**: Notarize with the API key when the Apple ID variables are unset (#791)
- **release**: Remove the Windows Authenticode signing (#791)


### Documentation
- **release**: The macOS notarization fails and the Windows signing blocks every release (#826) (#825)
- Update CHANGELOG.md for v0.20.1 [skip ci]


## [0.20.0] — 2026-11-15

### Bug Fixes
- **github**: Drop the pull request action draft when another row is selected (#338)
- **github**: Fix failing checks of a pull request with an agent (#238) (#792)
- **release**: Verify Windows signatures before the release is published (#672)
- **release**: Sign and verify the Windows CLI, document recovery (#672)
- **release**: Pass the path to pwsh through the environment, define matrix.environment (#672)
- **release**: Put the signing environment on the cli job (#672)
- **release**: Format release.yml with prettier (#672) (#799)
- **settings**: Validate imported entries in the resulting settings (#581)
- **settings**: Remove a last key with a comment above it in place (#581)
- **deliver**: Survive malformed event ts and act on the focused row (#584)
- **settings**: Named layouts take effect in resolve, server and rebuild (#609)
- **settings**: Keep project layouts on panes behind the trust gate (#609)
- **layouts**: Keep a template's layout name on save and warn about layouts[] in Settings
- **hooks**: The hooks offer proposes Gemini when Gemini CLI is not installed (#769) (#810)
- **sidebar**: The app and the TUI sort names differently (#770) (#811)
- **sidebar**: The focus after Close Space ignores the sort keys and worktree grouping (#767) (#813)
- **deliver**: A release gate for the human keeps the linked session blocked (#752) (#814)
- **bottom-panel**: The Events tab keeps switching its source run (#801) (#815)
- **events**: The Events tab shows the active run, newest first (#779) (#817)
- **deliver**: Hide runs of closed milestones and resolve bare #nr titles everywhere (#585)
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
- **github**: Review, draft and close actions on a pull request (#338)
- **github**: Merge a pull request, re-run failed checks and edit reviewers, labels and assignees (#339) (#789)
- **github**: Fix failing checks of a pull request with an agent (#238) (#792)
- **github**: Edit an issue from its detail pane (#340) (#793)
- **github**: Create, edit and close milestones (#343) (#790)
- **github**: Create issues and sub-issues and change the parent (#341) (#794)
- **github**: Multi-select and bulk actions in the issues tree (#795)
- **agents**: Opt-in classic Claude Code renderer in poimen terminals (#501) (#777)
- **settings**: Polish the Spaces page (#580) (#796)
- **bundle**: Authenticode-signed Windows installer and executables (#672) (#798)
- **bundle**: Authenticode-sign the Windows installer and executables (#672)
- **settings**: Export and import settings as JSON (#581) (#797)
- **settings**: Export and import settings as JSON (#581)
- **mcp**: Poimen mcp with read-only tools (#805)
- **deliver**: Runs view grouped by subject with a run timeline (#584) (#807)
- **deliver**: Runs view grouped by subject with a run timeline (#584)
- **settings**: Named layouts in the config, templates refer to them by name (#609) (#803)
- **settings**: Named layouts in the config, templates refer to them by name (#609)
- **mcp**: Install poimen mcp next to the agent hooks (#614) (#808)
- **deliver**: Keep every run of an open milestone (#687) (#816)
- **deliver**: Expandable milestone overview with issue states (#585) (#818)
- **deliver**: Expandable milestone overview with issue states (#585)
- **events**: Skipped tasks folded into one row (#781) (#819)
- **deliver**: Keep the earlier runs of a shown subject (#783) (#820)
- **deliver**: Notification-center entries for run attentions open the Runs view (#806) (#821)
- **events**: Runs grouped by subject with all events of a milestone (#780) (#822)
- **deliver**: One card per subject in the Deliver view (#782) (#823)


### Refactoring
- **backend**: Remove the herdr backend (#788)


## [0.19.0] — 2026-11-15

### Bug Fixes
- **notifications**: No sound for viewed panes, mixed batches follow enabled sounds (#724)
- **github**: Current milestone for names and insert numbers (#738) (#739)
- **server**: Umlauts are garbled when copying in a poimen terminal (no UTF-8 locale) (#741)
- **settings**: Spaces between the parts of the Backend and Agents list rows (#749) (#750)
- **agents**: One hook-kind list per side and start agents without hooks (#731)
- **agent**: Prompt an agent started without hooks (#731)
- **agent**: Prompt an agent started without hooks (#731)
- **sidebar**: Keep the branch token of a worktree and of mixed spaces on the base branch (#711)
- **terminal-view**: Open the search only while a terminal view has the focus (#714)
- **sidebar**: Settle the order inside the Agents sections (#722)
- **ci**: Set the dashboard title in the object form and match GravionLabs/ci workflows (Refs #729)
- **ci**: Format renovate.json5 with Prettier (#765) (#766)
- **status-bar**: Make the update popover opaque and closable (#732) (#764)


### Documentation
- **site**: Screenshots of a Flow run with subagents and skills (#733)
- Update CHANGELOG.md for v0.19.0 [skip ci]


### Features
- **notifications**: Sound when an agent is blocked or done (#724) (#734)
- **notifications**: Sound when an agent is blocked or done (#724)
- **sidebar**: Mark an agent as unread (#725) (#735)
- **sidebar**: Sort spaces by name with the sidebar.sort setting (#753)
- **console**: The TUI sidebar follows sidebar.sort (#754)
- **sidebar**: Worktrees below the space of their repository (#709) (#755)
- **server**: Support further agent harness types (#731) (#751)
- **server**: Support further agent harness types, Gemini CLI first (#731)
- **sidebar**: Pin spaces to the top (#710) (#756)
- **sidebar**: The branch token hides the default branch (#711) (#757)
- **sidebar**: The branch token hides the default branch (#711)
- **sidebar**: Sort spaces by attention and by recent activity (#712) (#758)
- **sidebar**: Sort spaces by attention and by recent activity (#712)
- **terminal-view**: Search in screen and scrollback (#714) (#759)
- **terminal-view**: Search in screen and scrollback (#714)
- **sidebar**: Priority order of the Agents section (#722) (#760)
- **sidebar**: Priority order of the Agents section (#722)
- **app**: Jump palette for agents and spaces (#723) (#761)
- **console**: Worktrees below the space of their repository in the TUI (#726) (#762)


### Security
- **ci**: Renovate, Dependabot alerts, secret scanning and CodeQL (#729) (#763)
- **ci**: Renovate, Dependabot alerts, secret scanning and CodeQL (#729) (#763)


## [0.18.0] — 2026-11-14

### Bug Fixes
- **remote**: Never connect a machine that was stopped while connecting
- **remote**: Check an already connected machine when the list is read
- **core**: Use the platform separator in repo and worktree paths (#282)
- **terminal-view**: Unfocused split pane follows its container (#702)
- **sidebar**: Align the space's second line and use the border color for splitters (#686)
- **sidebar**: Align the space's second line with its name
- **sidebar**: Import the renamed snapshot and spaces-store modules in sidebar-lines.spec (#704) (#705)


### Documentation
- Resolve AGENTS.md after rebase
- Describe the backend-neutral snapshot
- **adr**: Propose a terminal panel for shells in the app (ADR 0010)
- Update CHANGELOG.md for v0.18.0 [skip ci]


### Features
- **remote**: Machines in the settings and an SSH connection per machine (#279) (#688)
- **client**: Connect through a connector over a pipe
- **remote**: Machines in the settings and an SSH connection per machine
- **remote**: Machine check for prerequisites (#281) (#690)
- **remote**: Machine check for prerequisites (#281)
- **remote**: Check machine in the machine's context menu with the check result (#281)
- **server**: Repo.ensure and worktree.create for remote tasks (#282) (#691)
- **server**: Repo.ensure and worktree.create for remote tasks (#282)
- **sidebar**: Remote machines and their spaces in the sidebar (#280) (#694)
- **sidebar**: Remote machines and their spaces in the sidebar
- **sidebar**: Machine check in the context menu, fix duplicate Machines in app.ts (#280)
- **events**: Progress events of remote runs in the Deliver panel and Events tab (#692) (#696)
- **tasks**: Start a task on a remote machine (#283) (#695)
- **tasks**: Clean up merged task worktrees on a remote machine (#284) (#697)
- **server**: Worktree.cleanup for merged tasks on a remote machine (#284)
- **tasks**: Clean up merged tasks on connected machines (#284)
- **sidebar**: Actions and agent features on remote spaces (#693) (#699)
- **server**: Agent flow and transcripts of remote panes (#698) (#700)
- **server**: Agent flow and transcripts of remote panes (#698)


### Refactoring
- **core**: Move transcripts and copilot logs into poimen-core (#698)
- **app**: Backend-neutral snapshot wire shape and model (#586) (#701)
- **app**: Backend-neutral snapshot wire type
- **app**: Move the neutral model to core/snapshot.ts
- **app**: Neutral ids in SpaceOutcome, agent status event and command args


## [0.17.0] — 2026-11-12

### Bug Fixes
- Split panes show no divider between terminals (#654) (#658)
- **ui**: Draw a gutter between split panes (#654)
- **ui**: Highlight column dividers on hover and drag (#654)
- **pty-host**: Create the ConPTY without INHERIT_CURSOR (#602)
- **server**: Write host lines whole and kill on a connection of its own (#603)
- **server**: Restart a terminal with its full command and offer it in the split menu
- **ui**: Make split pane divider visible (#665) (#666)
- **installer**: Leave a user PATH at the NSIS string limit untouched (#671)
- **ui**: Keep the tone icon visible and add aria values to the Events column grips (#673)
- **bottom-panel**: Fixed width for the last Events column so header and rows align (#673)
- **notify**: UI freezes after hours because waiting OS notifications poll on the main thread (#676) (#677)
- **notify**: The app sends no system notifications (#676)
- **tui**: The console sends no system notifications (#676)


### Documentation
- **adr**: Record the observed ConPTY result of the host check (#602)
- Poimen sends no system notifications (#676)
- Update CHANGELOG.md for v0.17.0 [skip ci]


### Features
- **pty-host**: Poimen-pty-host binary with the host protocol and output ring (#602) (#659)
- **protocol**: Wire types of the host protocol (#602)
- **pty-host**: Poimen-pty-host binary with the host protocol and output ring (#602)
- **server**: Start terminals in PTY hosts and read them as a client (#603) (#660)
- **server**: Start terminals in PTY hosts and read them as a client (#603)
- **server**: Adopt running PTY hosts after a server update or crash (#604) (#662)
- **server**: Adopt running PTY hosts after a server update or crash (#604)
- **app**: Show terminals on an older host version with a restart (#606) (#663)
- **app**: Show terminals on an older host version with a restart (#606)
- **sidebar**: Path in the first line, branch and git status in the second line of a space (#667) (#670)
- **bottom-panel**: Resizable columns in the Events tab, wider task column (#673) (#675)
- **bottom-panel**: Resizable columns with a header and dividers in the Events tab (#673)


### Refactoring
- **bundle**: PATH hook with native NSIS commands instead of PowerShell (#671) (#674)
- **bundle**: PATH hook with native NSIS commands instead of PowerShell (#671)


## [0.16.0] — 2026-11-11

### Bug Fixes
- **cli**: Enable crossterm windows feature for poimen-console (#176)
- **cli**: -h/--help only counts as an option, not inside commands or text (#175)
- **server**: Stdio test sets Config.home after #511 and #278 met on release/next (#634)
- **protocol**: Send clients_changed only to declared clients (#512)
- **tui**: Parse non-ASCII keys in console.prefix without panicking (#515)
- **tui**: Compare paths without the verbatim prefix (#517)
- **tui**: Compare directories through same_dir in the task tests (#517)
- **flow**: Keep the arrows between sequential skills while a subagent runs (#626) (#643)
- **app**: Tab rename failures keep the terminal rename, protocol 5 for the trust handshake (#513)
- **app**: Keep the split layout when the tab-owning pane closes
- **app**: Resolve the successor leaf before the pane close completes
- **release**: Fill the nfpm variables before packaging the Linux CLI (#649)
- **console**: Wait for the split of the preset tab in the palette test (#649)


### Documentation
- Update CHANGELOG.md for v0.16.0 [skip ci]


### Features
- **cli**: Poimen attach for one terminal full screen (#176) (#627)
- **cli**: Poimen attach for one terminal full screen (#176)
- **cli**: Poimen CLI to list and steer terminals and agents (#175) (#631)
- **cli**: Poimen CLI to list and steer terminals and agents (#175)
- **server**: Stdio mode and Linux musl release builds of poimen-server (#630)
- **server**: Space.create applies the resolved layout with a trust handshake (#633)
- **protocol**: Client kinds on the event subscription (#512) (#636)
- **protocol**: Client kinds on the event subscription (#512)
- **tui**: Poimen opens the TUI with sidebar, one pane and a prefix key (#515) (#637)
- **tui**: Poimen opens the TUI with sidebar, one pane and a prefix key (#515)
- **tui**: Tabs and splits with prefix keys (#516) (#639)
- **tui**: Attention marks and notifications, app has priority (#518) (#641)
- **tui**: Command palette, project entries and task start (#517) (#640)
- **tui**: Command palette, project entries and task start (#517)
- **flow**: Larger zoom controls and layout direction in the Flow panel (#625) (#642)
- **agents**: Run title and picker show subject, current task and progress (#632) (#644)
- **app**: Tabs and layout from the server (#513) (#646)
- **app**: Tabs and layout from the server (#513)
- **server**: Space.apply_layout for rebuild and presets on the poimen backend (#645) (#648)
- **app**: Split panes in a terminal tab (#514) (#647)
- **app**: Split panes in a terminal tab (#514)


### Refactoring
- **core**: Share the color scheme and sidebar.rows parsers with the console (#515)


## [0.15.1] — 2026-11-09

### Bug Fixes
- **release**: Set the released version for every poimen crate in Cargo.lock (#620)


### Documentation
- Update CHANGELOG.md for v0.15.1 [skip ci]


## [0.15.0] — 2026-11-09

### Bug Fixes
- **server**: Print usage for --help and reject unknown arguments (#400) (#595)
- **spaces**: Spaces keep their directory and layout after a server restart (#579) (#598)
- **core**: Strip the verbatim prefix from the worktree test fixture path on Windows (#509)
- **core**: Make the worktree tests portable to Windows (#509)
- **terminal**: Claude Code's classic renderer overdraws its output (#502) (#617)
- **terminal**: Load Unicode 11 widths so Claude's classic renderer stays readable
- **agents**: Pane status stays working while a deliver loop it started is running (#540) (#619)
- **agents**: Keep a pane working while a deliver loop it started runs (#540)
- **agents**: Notify the end of a linked run once (#540)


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
- **server**: Separate stable and rc installations by a build-time channel (#590)
- **app**: Show RC in the title and the status bar of an rc build (#590)
- **server**: Tabs and split tree per space (#510) (#618)


### Refactoring
- **core**: Add the poimen-core crate with project, trust, templates, remote and layout (#508) (#596)
- **core**: Git, worktree, github and task start in poimen-core (#509) (#597)
- **core**: Move git, worktree, github and task start into poimen-core (#509)


## [0.14.0] — 2026-11-08

### Bug Fixes
- **sidebar**: Clear the tab drop marker over a refused row, document the tab order (#556)
- **server**: Ignore a broken pipe in the hook test helper (#527) (#546)
- **deliver**: Reducer and panel read the agent-events core (#576)
- **panes**: A renamed agent pane shows its name (#539) (#577)


### Documentation
- **adr**: Plugin system with sandboxed worker and view contexts (#550) (#551)
- **adr**: Terminal ownership in a stable PTY host (#573)
- Update CHANGELOG.md for v0.14.0 [skip ci]


### Features
- **sidebar**: Reorder spaces by drag and drop (#555) (#569)
- **sidebar**: Reorder tabs of a space by drag and drop (#556) (#571)
- **sidebar**: Reorder tabs of a space by drag and drop (#556)
- **deliver**: Reducer and panel read the agent-events core (#576)


### Refactoring
- **ci**: Pages.yml uses the ci VitePress workflow (#568) (#578)


## [0.13.0] — 2026-11-08

### Bug Fixes
- **github**: Contrast for every badge tone, role=img checks, ready-to-close needs closed issues (#335)
- **backend**: Offer a confirmed restart of an outdated poimen-server (#500) (#560)
- **sidebar**: Keep the space actions on line 1 (#521)
- **deliver**: Panel shows a running loop as finished after one PBI session ended (#537) (#565)
- **deliver**: Keep a running loop running when status.json says done with open items (#537)
- **deliver**: Tone ignores the dropped release item of a premature done (#537)
- **deliver**: Delivered entries link to the pull request, never the issue (#538) (#566)
- **deliver**: Show no pull request link for a delivered entry whose prUrl is not a pull request (#538)
- **deliver**: A delivered entry without a pull request event has no prUrl (#538)


### Documentation
- **release**: Run the RC test beside the release PR (#482) (#536)
- **agents**: Name the changed default for existing installations (#526)
- Update CHANGELOG.md for v0.13.0 [skip ci]


### Features
- **github**: Sub-pages with a left navigation and a shared repository filter (#529)
- **github**: Readable density, status badges and grouped rows (#335) (#531)
- **github**: Readable density, status badges and grouped rows (#335)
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
- **sidebar**: Split the space row into two lines (#521)
- **deliver**: Deliver panel reads progress events instead of status.json (#480) (#562)
- **agents**: Events tab in the bottom panel (#481) (#563)
- **templates**: Create the default space template and layout on the first start (#526) (#564)
- **templates**: Seed the default space layout and template on the first start (#526)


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
- **deliver**: Watch deliver loop status files (#439)
- **deliver**: Deliver panel with live progress of deliver loops (#439)
- **release**: SHA256SUMS and build provenance for the installers (#522) (#523)
- **release**: SHA256SUMS and build provenance for the installers (#522)


## [0.11.0] — 2026-11-06

### Bug Fixes
- **spaces**: Focus the inline rename input (#370)
- Replace the updater signing key (#459) (#460)
- **agents**: Copilot token usage and a testable token row
- **terminal**: Reset the font size by removing the key (#456)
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
- **spaces**: Rename a space
- **server**: Tokens per terminal via terminal.report_tokens and a report CLI (#438) (#463)
- **server**: Tokens per terminal via terminal.report_tokens and a report CLI (#438)
- **spaces**: Space templates per directory with agent and layout (#464)
- **spaces**: Match space templates by GitHub owner or Azure DevOps project (#445) (#465)
- **settings**: Spaces page to edit space templates (#446) (#466)
- **explorer**: Filter the directories by name (#467)
- **agents**: Token usage per node in the flow view (#454) (#468)
- **agents**: Token usage per node in the flow view
- **terminal**: Larger default terminal font on Windows (#456) (#469)
- **terminal**: Larger default terminal font on Windows (#456)


### Refactoring
- **tasks**: Task modes start agents through the harness registry (#349) (#448)


## [0.10.0] — 2026-11-06

### Bug Fixes
- **server**: Private socket directory, ship the server as a sidecar (#151)
- **tasks**: Run the tab of a tab-mode task after the trust answer (#191)
- **tasks**: Check for uncommitted changes before a cleanup command (#192)
- **github**: Match a pull request's head branch only when it is not in a fork (#236)
- **changes**: Use the repository root for paths, report real base, bound file reads (#242)
- **changes**: Push explicitly to the same-named branch, literal pathspecs (#247)
- **github**: Balance braces in branch pull request query (#354) (#388)
- **spaces**: Give feedback when creating a space opens an existing one (#355) (#389)
- **spaces**: Show closing state and avoid disconnect flash (#356) (#390)
- **settings**: Stack notification checkboxes (#360) (#391)
- **notify**: Taskbar icon notification count keeps growing (#371) (#393)
- **notify**: Withdraw seen notifications from the tray (#371)
- **notify**: Derive dock badge and tray withdrawal from Attention (#371)
- **tabs**: Overflowing tabs cannot be reached with the mouse (#376) (#394)
- **tabs**: Scroll buttons and all-tabs menu for overflowing tabs (#376)
- **tab-bar**: Keep manual scroll on status updates, cover drag and drop while scrolled
- **tab-bar**: Reveal the tab on every user activation, not only on activeId change
- **build**: Pnpm tauri dev cannot determine which binary to run (#392) (#395)
- **build**: Set default-run so pnpm tauri dev starts the app (#392)
- **build**: Drop stray default-run from workspace.package (#392)
- **spaces**: A space in a parent directory swallows new spaces of its repositories (#397) (#398)
- **spaces**: Match a space only by a pane in the chosen directory (#397)
- **backend**: Report the agent and its session of a terminal (#401) (#402)
- **agents**: The poimen backend never reports done (#406) (#413)
- **agents**: Report done when a turn ends on the poimen backend (#406)
- **ui**: Name the active backend in user-facing text (#407) (#414)
- **client**: Allow socket timeouts after the peer shut down on macOS
- **backend**: Remove the unused ensure_poimen_server command (#409) (#418)
- **agents**: Offer only hook-reporting agent kinds on the poimen backend (#420)
- **spaces**: A task space without terminals is not found on the poimen backend (#411) (#421)
- **spaces**: Find a task space without terminals on the poimen backend
- **spaces**: Skip a labelled space in another directory in find_space
- **app**: Compile changes.rs on Windows
- **app**: Find the bundled poimen-server.exe beside the app
- **app**: Start poimen-server on Unix when the socket directory is loose
- **backend**: Stage poimen-server out of the AppImage mount (#424)
- **agents**: Agent arguments are quoted for the terminal's shell (#426) (#434)
- **agents**: Quote agent arguments for the terminal's shell (#426)
- **agents**: Quote PowerShell metacharacters in agent arguments (#426)
- **backend**: Offer the hooks again when they go missing (#427) (#435)
- **docs**: README describes both backends and all platforms (#428) (#436)
- **docs**: README describes both backends and all platforms (#428)
- **docs**: Make shared README passages backend-neutral (#428)
- **backend**: Hooks status does not stage the server (#429) (#437)


### Documentation
- **roadmap**: Add ROADMAP.md with the plan for M10 to M13 (#351)
- Describe pr_worktree in AGENTS.md (#236)
- **roadmap**: Update ROADMAP.md for M10 to M14 (#373) (#374)
- **roadmap**: Update ROADMAP.md for M10 to M13 (#373)
- **roadmap**: Split M10, new M11, shift M11 to M13 to M12 to M14 (#373)
- **roadmap**: Sizes of the M10 bugs, decision on #355 (#373)
- **spaces**: Update create_space comment to the exact-directory rule (#397)
- Correct stale statements about the poimen backend (#408) (#415)
- **protocol**: Unix socket and named pipe transport
- Windows support in README, download and installation guide
- Update CHANGELOG.md for v0.10.0 [skip ci]


### Features
- **server**: Poimen-server with PTY sessions and socket API (#151) (#363)
- **server**: Poimen-server with PTY sessions and socket API (#151)
- **server**: Headless terminal state and attach snapshot (#152) (#364)
- **backend**: Poimen backend in the app (#153) (#365)
- **backend**: Poimen backend in the app (#153)
- **agents**: Agent status from Claude Code hooks (#154) (#366)
- **agents**: Agent status from GitHub Copilot CLI hooks (#155) (#367)
- **agents**: Start an agent and send a prompt on the poimen backend (#156) (#368)
- **server**: Answer terminal queries while no app is attached (#369)
- **tasks**: Issue picker dialog (#189) (#372)
- **tasks**: Create the worktree for an issue (#375)
- **tasks**: Start a task in a new space (#191) (#377)
- **tasks**: Start a task in a new space
- **tasks**: Clean up merged task worktrees (#192) (#378)
- **tasks**: Clean up merged task worktrees
- **tasks**: Start a task from an issue link in a terminal (#193) (#379)
- **github**: Worktree for a pull request (#236) (#380)
- **github**: Worktree for a pull request (#236)
- **changes**: Diff of a worktree against its base (#242) (#381)
- **changes**: Diff of a worktree against its base
- **changes**: Changes tab with file list and CodeMirror merge view (#243) (#382)
- **changes**: Syntax highlighting in the diff (#244) (#383)
- **changes**: Line comments sent to the agent as one prompt (#245) (#384)
- **changes**: Show review findings as comments in the diff (#246) (#385)
- **changes**: Stage, commit and push from the Changes tab (#247) (#386)
- **changes**: Stage, commit and push from the Changes tab (#247)
- **settings**: Color scheme on the Appearance page (#350) (#399)
- **icon**: Terminal panel around the crook in the app icon (#403) (#404)
- **backend**: Poimen as the default backend (#173) (#405)
- **server**: Local sockets via interprocess (named pipes on Windows) (#412) (#419)
- **client**: Connect through a transport over interprocess local sockets
- **server**: Run the poimen backend on Windows (#416) (#422)
- **protocol,server**: Windows socket and state paths
- **server**: Windows default shell
- **server**: Terminal.detach for clients without socket shutdown
- **app**: Start poimen-server detached on Windows
- **server**: Claude Code and Copilot hooks on Windows


### Refactoring
- **backend**: Backend trait over the herdr client (#150) (#362)
- **backend**: Backend-neutral space and terminal types in the frontend (#153)
- **server**: Listen through the transport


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
- Name milestones M<n> while open
- Closed milestones are renumbered M1 to M7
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
- **sidebar**: Reach the focused treeitem with ::ng-deep to show the close icon (#290)
- **command-palette**: Popup is centred on the window instead of the terminal (#292) (#297)
- **command-palette**: Centre the popup on the editor area (#292)
- **command-palette**: Fall back to window centre when no tab is open (#292)


### Documentation
- **site**: Stop publishing the ADRs on the site (#289) (#291)
- Update CHANGELOG.md for v0.7.0 [skip ci]


### Features
- **sidebar**: Close a space with an icon left of the chevron (#290) (#295)
- **sidebar**: Close a space with an icon left of the chevron (#290)
- **prompt-bar**: Show the prompt bar only in read-only agent tabs (#293) (#296)


## [0.6.0] — 2026-11-04

### Bug Fixes
- **app**: Build on Windows and talk to herdr over its named pipe (#218) (#220)
- **app**: Build on Windows and talk to herdr over its named pipe (#218)
- **app**: Compile pipe_name only on Windows and in tests (#218)
- **settings**: Add explorer folders on Windows (#221) (#222)
- **agents**: Hide the blue drag handle at the end of flow edges (#219) (#225)
- **app**: Do not mark already-done panes unread when the first real snapshot arrives
- **app**: Open the clicked notification's tab through the plugin's action events
- **app**: Report notification clicks on macOS and bring the window to the front
- **terminal**: Map mouse cells onto the herdr frame grid (#166) (#253)
- **app**: Find herdr on the Windows PATH (#267) (#269)
- Release review 0.6.0 findings (Windows paths, notification wording, docs) (#268) (#271)
- Windows paths in the Rust backend and a shared herdr directory (#268)
- Windows cwd names in the UI and one notification wording (#268)
- Site sidebar from the ADR files, ADR heading form, AGENTS.md ADR 0005 (#268)
- **app**: Keep the herdr config test inside its temp home and reword the ADR 0004 decision
- **app**: Group the pane menu by plugin name and harden its keyboard handling (#273)
- **notifications**: Send done once per pane after it stayed done (#286)
- **app**: Group palette plugin actions and panes by plugin id under the plugin name (#274)


### Documentation
- **site**: Landing page with downloads and installation guide on GitHub Pages (#216) (#261)
- **site**: Landing page, download links, installation guide and decisions (#216)
- **site**: Link the site in README and AGENTS (#216)
- **adr**: GitHub views and agent harnesses native in poimen (#229) (#263)
- **adr**: GitHub views and agent harnesses native in poimen (#229)
- **adr**: Accept ADR 0005 (#229)
- **site**: Real screenshots of sidebar, tabs and color schemes (#216) (#266)
- **site**: Real screenshots of sidebar, tabs and color schemes (#216)
- **site**: Fix the color scheme screenshot file names (#216)
- Update CHANGELOG.md for v0.6.0 [skip ci]


### Features
- **agents**: Flow tab and subagent views for GitHub Copilot CLI panes (#219) (#224)
- **agents**: Flow tab and subagent views for GitHub Copilot CLI panes (#219)
- **agents**: Small muted edge anchors in the flow view (#219)
- **notify**: Attention ring and unread badges (#28) (#227)
- **notify**: Attention ring and unread badges
- **notify**: System notification that jumps to the tab (#29) (#228)
- **notify**: System notification that jumps to the tab
- **notify**: Dock badge with the waiting count (#30) (#240)
- **notify**: Notification center view with recent agent status changes (#31) (#241)
- **agents**: Send a prompt without focusing the terminal (#34) (#262)
- **adr**: GitHub views and agent harnesses native in poimen (#229) (#263)
- **sidebar**: Close a space (#270) (#275)
- **status-bar**: Keyboard shortcuts overview (#272) (#276)
- **sidebar**: Group the context menu by plugin (#273) (#285)
- **sidebar**: Group the context menu by plugin (#273)
- **notifications**: Send done notifications once and add switches to the settings view (#286) (#287)
- **settings**: Notification switches in the settings view (#286)
- **command-palette**: Compact JetBrains-style popup (#274) (#288)
- **command-palette**: Compact JetBrains-style popup (#274)


## [0.5.0] — 2026-11-03

### Bug Fixes
- **plugins**: Persist and prune the plugin pane mapping, scope the close entry (#41)
- **deliver**: Bound the login shell PATH read, guard non-GitHub start, document deviations (#43)
- **agents**: Validate session ids, linear tailer, race-free subagent watch (#102)
- **flow**: Mark failed nested agent calls and document Flow tab limits (#104)
- **agents**: Close the flow tab with its pane (#196)
- **agents**: Draw the connections of the flow view (#199) (#200)
- **app**: Never start a second herdr for a bound but silent socket (#211)
- **app**: Bound herdr auto start by a clock deadline (#211)
- **app**: Clear a failed herdr start once herdr connects and resolve one herdr binary (#213) (#214)


### Documentation
- **adr**: Own terminal backend without herdr (#149) (#158)
- **adr**: Native views for herdr plugins (#42) (#165)
- **adr**: Leaving herdr for native plugin views (#187) (#194)
- **adr**: Leaving herdr for native plugin views (#187)
- **adr**: Label the leaving-herdr triggers as a reading of ADR 0003 (#187)
- Update CHANGELOG.md for v0.5.0 [skip ci]


### Features
- **plugins**: Command palette over plugin actions (#39) (#160)
- **plugins**: Plugin actions in menus and the pane context menu (#40) (#162)
- **plugins**: Plugin panes open as tabs (#41) (#164)
- **plugins**: Plugin panes open as tabs (#41)
- **deliver**: Native deliver board panel (#43) (#167)
- **deliver**: Native deliver board panel (#43)
- **agents**: Output panel with live subagent transcripts (#102) (#168)
- **agents**: Watch and parse Claude Code subagent transcripts (#102)
- **agents**: Output panel state, toggleOutput shortcut and menu item (#102)
- **agents**: Output panel with live subagent transcripts (#102)
- **agents**: Flow graph of runs, skill calls and subagents (#104) (#178)
- **agents**: Flow graph of runs, skill calls and subagents (#104)
- **agents**: Set the bottom panel apart from the editor panes (#195) (#197)
- **agents**: Set the bottom panel apart from the editor panes (#195)
- **agents**: Visible splitter between editor and panel (#195)
- **agents**: Open the flow of a pane as an editor tab (#196) (#198)
- **agents**: Open the flow of a pane as an editor tab (#196)
- **agents**: Status bar button to show the closed output panel (#201) (#202)
- **sidebar**: Frame the sidebar like the bottom panel (#203) (#204)
- **editor**: Frame the editor area like the sidebar and panel (#205) (#206)
- **sidebar**: Frame the activity bar like the other surfaces (#207) (#208)
- **agents**: Icon toolbar and minimap swap in the flow view (#209) (#210)
- **app**: Start the herdr server automatically when it is not running (#211) (#212)
- **app**: Start the herdr server when it is not running
- **app**: Show herdr start failures with Retry and the autoStart setting


### Refactoring
- **agents**: Key subagent watches by follower (#196)
- **app**: Share the GUI PATH resolution in gui_path


## [0.4.0] — 2026-11-02

### Bug Fixes
- **terminal**: Ctrl+click does not open links on Linux and Windows (#91) (#92)
- **terminal**: Highlight links on hover and open them with Cmd (macOS) or Ctrl (#91)
- **terminal**: Open links with Cmd or Ctrl in input mode (#91)
- **layout**: Tab header and terminal follow the light theme (#93) (#95)
- **terminal**: Keep the split shortcut from xterm so it is not sent to the pane as SIGQUIT (#23)
- **terminal**: Trim trailing punctuation of detected links like link-trim (#36)
- **explorer**: Restore expanded folders under a ~ root (#99)
- **activity-bar**: Draw the view icons as inline svgs (#129) (#130)
- **settings**: Selected color scheme is unreadable in dark schemes (#139) (#143)
- **settings**: Do not add an explorer root twice under another spelling (#157)


### Documentation
- **adr**: ADR 0002 color schemes (#124)
- Update CHANGELOG.md for v0.4.0 [skip ci]


### Features
- **tabs**: Split editor groups (#23) (#103)
- **tabs**: Split editor groups (#23)
- **layout**: Restore tabs and layout on restart (#105)
- **app**: Menu bar and editable keyboard shortcuts (#106)
- **panes**: New terminal, split and close pane from the UI (#32) (#107)
- **agents**: Start an agent in a pane and rename agents and panes (#108)
- **terminal**: Copy and paste in terminal tabs (#35) (#109)
- **terminal**: Clickable links open in the system browser (#36) (#119)
- **terminal**: Open OSC 8 hyperlinks through the opener (#36)
- **sidebar**: Configurable rows of the spaces tree (sidebar.rows) (#121)
- **spaces**: Create a space from a directory (#98) (#122)
- **explorer**: Directory tree view in the activity bar (#99) (#123)
- **explorer**: Directory tree view in the activity bar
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
- **sidebar**: Compact rows and herdr-style info in the spaces tree
- **sidebar**: Two-line pane rows, aggregate workspace state, open-row style
- **sidebar**: Show herdr label for terminal rows, widen tree indent (#72)
- **sidebar**: Uneven row heights, duplicated agent title (#73) (#74)
- **sidebar**: Uniform rows, single agent title, active pane marker (#73)
- **sidebar**: Collapse via right-edge chevron and readable open row names
- **app**: Titles Spaces and Poimen, tab header with workspace, clearer active row (#75) (#78)
- **app**: Titles Spaces and Poimen, tab header with workspace, clearer active row
- **sidebar**: Readable text on the active row tint, workspace in close label (#75)
- **status-bar**: Set released version in manifests, show herdr version without protocol
- **terminal**: Keep read-only tabs read-only, classify held controller, report input after first frame
- **terminal**: Keep the held state on resize, drop stale connects
- **terminal**: Keep padding off the element xterm fits into (#83)
- **terminal**: Mouse clicks do not reach the pane application in input mode (#81) (#84)
- **terminal**: Forward mouse events to the pane application in input mode
- **terminal**: Shift bypasses mouse forwarding, release drags, gate on opened mode
- **terminal**: Open http(s) links in the terminal output in the default browser (#88) (#90)


### Documentation
- Update CHANGELOG.md for v0.3.0 [skip ci]


### Features
- **layout**: Poimen and herdr version in the status bar (#76) (#79)
- **layout**: Show poimen and herdr version in the status bar
- **tabs**: Input mode by default when no other client controls the pane (#77) (#82)
- **tabs**: Input mode by default when no other client controls the pane
- **layout**: Flat mode button instead of a switch in the status bar (#86)
- **layout**: Theme button in the toolbar (light, dark, system) (#87) (#89)


## [0.2.0] — 2026-11-02

### Bug Fixes
- **app**: Feed row text from agent_status and deliver_step, drop guessed fields (#20)
- **sidebar**: Report a second click or Enter on the same row (#60) (#61)
- **terminal**: Propagate the size after a font change (#62) (#63)


### Documentation
- Update CHANGELOG.md for v0.2.0 [skip ci]


### Features
- **layout**: Activity bar, resizable sidebar and main area (#54)
- **sidebar**: Spaces tree with agents and terminals (#20) (#56)
- **sidebar**: Spaces tree with agents and terminals
- **tabs**: Editor tabs for open panes (#21) (#57)
- **layout**: Status bar with connection, waiting agents and active tab (#22) (#58)
- **settings**: Settings file with theme and terminal font (#27) (#59)


## [0.1.0] — 2026-11-02

### Documentation
- **adr**: Frontend stack Angular 22 and helix-ui (#17) (#48)
- Describe the Angular frontend and its checks (#18)
- Update CHANGELOG.md for v0.1.0 [skip ci]


### Features
- **app**: Add poimen app icon (#25) (#47)


### Refactoring
- **app**: Move the spike UI to Angular and helix-ui (#18) (#49)
- **app**: Move the spike UI to Angular 22 and helix-ui (#18)



