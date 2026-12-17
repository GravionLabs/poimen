# ADR 0007: Plugin system with sandboxed worker and view contexts

- Status: Proposed; Not built; deferred past 1.0 (ADR 0039), Feature #549
- Date: 2026-11-08
- Amended: 2026-12-06 (#1010: authority levels, pinned installs, network isolation at the webview level)
- Issues: #550, #786, #1010, Feature #549, Feature #957
- Supersedes: [ADR 0005](0005-github-views-and-agent-harnesses.md) (in part: the section "No plugin system now, one later")
- Builds on: [ADR 0003](0003-own-terminal-backend-without-herdr.md), [ADR 0005](0005-github-views-and-agent-harnesses.md)

## Context

ADR 0005 built GitHub views, harnesses, tasks and diff review as built-in features and deferred a plugin system to its own ADR, "once the built-in features show which extension points are stable". Those features now exist and share the same entry points: the command palette (`src/app/core/command-palette.ts`, `PoimenCommand`), editor tabs (`src/app/core/editor-tabs.ts`, `TabKind`), the activity bar and sidebar, the settings view and color schemes (ADR 0002). Each new feature so far adds a value to a closed union such as `TabKind` and a case in core code.

The removed herdr integration (#234) showed what not to repeat: plugins as Node processes that only exist on one backend and need a runtime next to poimen on every machine.

A plugin can do real damage in poimen. The app starts agents and terminals, writes into panes and runs `gh` and `git` with the user's logins. The project config already has a trust check for exactly this reason (#255, `src-tauri/src/trust.rs`). The webview currently runs without a content security policy (`"csp": null` in `tauri.conf.json`).

Prior art: [Asyar](https://github.com/Xoshbin/asyar), a Tauri 2 launcher with a mature extension system (docs under `docs/explanation/`: two-tier model, extension runtime, IPC bridge, permission system). Its host (`asyar-launcher`) is **GPL-3.0-only**. Only `asyar-sdk` and `asyar-ext-builder` are MIT, and both are tied to Asyar's service catalog. poimen is MIT, so it takes over Asyar's concepts, not its code.

Second prior art: [Paperclip](https://github.com/paperclipai/paperclip), a Node server with a React UI for teams of agents. Its plugin spec (`doc/plugins/PLUGIN_SPEC.md`) answers the same questions for a server product: one worker process per plugin over JSON-RPC on stdio, capabilities declared in the manifest and enforced by the host, UI contributions in named slots, a data and action bridge between plugin UI and worker, and fixed rules for failure and shutdown. Paperclip is **MIT**, so its concepts and its code may be used. Its stack (Node, React, Postgres) keeps the reusable code small. Compared on 2026-11-15 (#786).

Third prior art: [Orca](https://github.com/stablyai/orca) ships a plugin system (its `docs/reference/plugin-manifest.md`, `plugin-isolated-frames.md`, `plugin-catalog.md` and `plugin-listing-policy.md`; compared on 2026-11-19 at commit b080468, item W7 of #957). Four of its rules were not in this ADR yet: plugins are ranked by authority, so a theme does not go through the consent of a plugin with code; an install is pinned to a commit and a hash; a plugin frame gets no network from the webview itself; and a CSP alone does not do that, because DNS prefetch and WebRTC pass it. The amendment of #1010 adds them below.

## Decision

### Two tiers, one contribution API

- **Built-in features** (tier 1) stay Angular code in the app. They register what they contribute (palette commands, tab kinds, sidebar panels, settings sections, themes) in one **contribution registry** instead of extending closed unions in core files. They run unsandboxed.
- **Plugins** (tier 2) are installed from disk and contribute the same kinds of things through the same registry, from a sandbox, over a message bridge.
- A built-in feature can be disabled. Its UI contributions disappear, and its service (for example the shared `gh` client) stays available to plugins that hold the matching permission.

### Authority levels

Every plugin has one authority level, least first. Each level may do everything of the levels before it and adds one kind of authority. poimen applies the least level that covers a plugin, and the consent grows with the level.

| Level | Contains | Runs code | Consent |
|---|---|---|---|
| 1. Data | color schemes (ADR 0002), themes, icon or sound sets: files that poimen reads and validates | no | none; the install itself is the user's action, and the pin below still applies |
| 2. Declarative contributions | palette commands, keybindings, menu entries, settings sections and templates that name an existing host action with fixed arguments | no | yes: the dialog lists the contributions and every permission the named host actions need |
| 3. Sandboxed views | views in a slot (`editorTab`, `sidebarPanel`), with the network isolation below | yes, in the view only | yes: contributions, permissions and the view slots |
| 4. Worker logic | a Web Worker that lives while the plugin is enabled (event subscriptions, handlers, timers) | yes, also without an open view | yes: as level 3, and the dialog says that the plugin runs in the background |
| 5+. Reserved | levels above the worker that give a plugin a native part outside the webview sandbox, for example the native companion that the browser pane ADR (#1353) needs | yes, native | defined by the ADR that adds the level; never reachable through `plugin.json` alone |

- The level is **derived from the manifest, not declared**: `type: "theme"` or data only gives level 1, `contributes.commands` and `contributes.settings` without `views` or `worker` give level 2, `contributes.views` gives level 3, `worker` gives level 4. A plugin cannot claim a lower level than its contents.
- A declarative contribution (level 2) can only name host actions from a closed list. A host action that needs a permission (for example `panes:write`) needs that permission in the manifest and its consent, as for code.
- A permission never raises the level, and a level never grants a permission. Level and permissions are both shown in the consent dialog and both are part of the consent.
- An update that raises the level needs consent again, like one that adds a permission (see the pin below).
- The levels from 5 on are kept free on purpose. A level that runs native code (a companion process, a native webview outside the app window) is added by its own ADR, which states how that code is pinned, started and stopped. The numbering of levels 1 to 4 does not change when it is added. The browser pane ADR ([ADR 0032](0032-browser-pane-for-agents.md), #1353) is expected to be the first.

### Manifest and discovery

- Each plugin is a directory `<config dir>/plugins/<id>/` with a `plugin.json`. The directory name equals `id` (reverse domain, for example `com.example.ports`).
- The schema is closed: an unknown field fails discovery (`deny_unknown_fields`). Its fields are `id`, `name`, `version`, `description`, `author`, `minAppVersion`, `type` (`plugin` or `theme`), `contributes` (`commands`, `views`, `settings`), `worker`, `permissions` and `permissionArgs`. The amendment of #1010 keeps this rule as it is: it adds no field, since the level is derived.
- `minAppVersion` is the minimum poimen version. A plugin whose `minAppVersion` is newer than the running poimen fails discovery with that reason and is not started.
- At startup poimen reads the manifests only. A plugin's code runs only when the plugin is enabled.
- Development: `poimen plugin link <dir>` (CLI of #175) registers a source directory. Version 1 has no store; a plugin is installed from a repository or a local directory and pinned as described below, followed by consent.
- A linked plugin may name a development URL (`devUrl`, for example a Vite server on `localhost`). Its views then load from that URL instead of `poimen-plugin://`, so the author gets hot reload. Only a linked plugin may do this, and only for a loopback address. The bridge and the permission gate are unchanged. (Paperclip: `devUiUrl`.)
- A view names its **slot** from a closed list. Version 1 has `editorTab` and `sidebarPanel`. The host decides which slots exist and when a view is mounted in one; a new slot is added to the list, never invented by a plugin. (Paperclip: `ui.slots[]` with page, detail tab, dashboard widget and sidebar.)

### Worker and view contexts

Each enabled plugin gets up to two separate JavaScript contexts that share no state:

| Context | Runs as | Lifetime | Holds |
|---|---|---|---|
| Worker | Web Worker, no DOM | while the plugin is enabled | event subscriptions, palette command handlers, timers, RPC handlers |
| View | `<iframe sandbox="allow-scripts allow-same-origin allow-forms">` inside an editor tab or sidebar panel | while the tab or panel is open, evicted after idle | UI only |

The view calls the worker through an RPC carried by the host (correlation id, default timeout of 5 s, abort signal). Because the view is an iframe, a plugin can use any UI framework. poimen ships the helix-ui design tokens as a CSS file so plugin views match the app.

### Plugin URI scheme

- Plugin files are served from the custom scheme `poimen-plugin://<id>/…`. The Rust handler rejects `..` segments and serves only from the plugin's directory.
- Lookup order is dev link, then built-in, then user directory, so a plugin cannot shadow a built-in id.
- Every response carries a strict CSP: scripts, styles and fonts only from the plugin's own origin, no remote `script-src` or `img-src`, `connect-src 'none'`. Network access goes through a host service.
- Precondition: the app window itself gets a real CSP instead of `"csp": null`.
- The CSP is defense in depth, not the network boundary. The boundary is the webview, as the next section states.

### Network isolation at the webview level

A plugin view or worker gets no network of its own. Its only way out is the `network` permission, served by the host in Rust with the host list of `permissionArgs`. A CSP does not give this: DNS prefetch (`<link rel="dns-prefetch">`, `preconnect`, anchors) resolves names and so leaks data in the query, and WebRTC (`RTCPeerConnection` with ICE and STUN) opens UDP connections that no CSP directive covers. The denial is therefore set on the webview through the platform API.

Plugin views are iframes inside the app window, and plugin workers are Web Workers of the app window, so a setting of the webview applies to the app's own frontend too. That is intended: the app frontend loads nothing remote today (no remote image, script or `fetch`; GitHub, git, Azure DevOps and the updater run in Rust or in a CLI). The rule becomes: **the app webview has no network, only its own schemes** (`tauri:`, `ipc:`, `poimen-plugin:`, and on Windows the `*.localhost` hosts that Tauri maps them to). A later change that wants a remote resource in the frontend fetches it in Rust.

Tauri 2 exposes the native webview through `Webview::with_webview` (and on Windows `additional_browser_args` of the window builder), so each control below is reachable without a fork of Tauri or wry.

| Platform | Requests (`fetch`, XHR, WebSocket, subresources) | DNS prefetch | WebRTC | Gap and replacement |
|---|---|---|---|---|
| Windows, WebView2 | `--proxy-server` to a closed loopback port with no bypass list, `--host-resolver-rules="MAP * ~NOTFOUND"` (browser arguments of the WebView2 environment); a `WebResourceRequested` filter on all request source kinds that answers 403 for every host but Tauri's own as a second layer | covered by the host resolver rules: no name resolves | `--force-webrtc-ip-handling-policy=disable_non_proxied_udp`: WebRTC may use only the proxy, which is closed | none expected; the spike below confirms that Tauri's own `*.localhost` requests are intercepted before the resolver and the proxy |
| macOS, WKWebView | a `WKContentRuleList` that blocks every URL (`url-filter: ".*"`) followed by `ignore-previous-rules` for Tauri's schemes and `poimen-plugin:`; it applies to all frames | WebKit's DNS prefetching is off by default in WKWebView; the content rule list blocks `preconnect` as a load | **no public API switches WebRTC off** in WKWebView | replacement: a `WKUserScript` at document start in all frames (`forMainFrameOnly: false`) that removes `RTCPeerConnection`, `webkitRTCPeerConnection` and `RTCDataChannel` before plugin code runs, together with `frame-src 'self'` in the plugin CSP so that a plugin cannot open a fresh frame without the script; if the spike shows a way around it, level 3 and 4 plugins stay off on macOS until it is closed |
| Linux, WebKitGTK | a user content filter (`WebKitUserContentFilterStore`, same JSON rule format as macOS) added to the user content manager of the webview; the network proxy settings of the website data manager (`WEBKIT_NETWORK_PROXY_MODE_CUSTOM` to a closed loopback port) as a second layer | `WebKitSettings:enable-dns-prefetching` set to false | `WebKitSettings:enable-webrtc` set to false (also the default) | none expected |

- The settings are applied before the first page loads and are checked at startup; if one cannot be applied (an old WebView2 runtime, an old WebKitGTK), plugins of level 3 and 4 are not started and the plugin view says why. Level 1 and 2 need no network denial, since they run no code.
- A linked plugin with a `devUrl` needs one loopback origin. In that mode, and only for that origin, the block list gets one exception; the app shows that a development plugin has network.
- The spike before acceptance: a test plugin tries, from a view and from its worker, `fetch`, WebSocket, an image, `dns-prefetch`, `preconnect`, `RTCPeerConnection` with a STUN server and a nested frame, on each platform, and records what got out. Its result is added to this table.

### Message bridge and permission gate

- Plugin contexts have **no Tauri IPC**. The Tauri capabilities stay scoped to the app's own window. Every call goes `postMessage` → host router → Tauri command.
- Every message is `{ type, messageId, payload }`, with `type` as `poimen:api:<service>:<method>`. The host answers every message, if necessary with an error, so no call hangs.
- The router runs a fixed pipeline: filter by protocol, identify, check permission, dispatch.
- The caller's identity comes from `event.source` (which worker or iframe sent it), **never from the payload**.
- Permissions are checked twice and fail closed: in the frontend router and again in Rust.

### Permissions and consent

Initial permission set (names are a proposal):

| Permission | Allows | `permissionArgs` |
|---|---|---|
| `spaces:read`, `panes:read` | list spaces, panes, sessions; receive their events | – |
| `agents:read` | agent status events | – |
| `palette`, `views` | contribute commands, tabs and panels | – |
| `panes:write` | send input to a pane | – |
| `process:spawn` | start a program in a new pane | `programs`: argv templates, never shell strings (rule of #235) |
| `files:read` | read files | glob list |
| `github:read` | read through the shared `gh` client | – |
| `network` | HTTP requests through the host | host list |

Before a plugin's first start, the user sees its level, its permissions and their arguments in a consent dialog, similar to the trust dialog (level 1 has no dialog, see the levels above). The consent is stored with the plugin's pin, below: the SHA-256 over the whole installed plugin tree, not only over `plugin.json` as `trustedProjects` does (#255). A hash of the manifest alone would let the code change under the same consent. A changed tree needs consent again. This also covers an upgrade that asks for more permissions or a higher level. (Paperclip: `upgrade_pending` until the operator approves the new capability set.)

### Pinned installs

- An install from a repository (`poimen plugin install <repository> [--ref <ref>]`) resolves the ref to a **commit SHA** once, fetches that commit and installs its plugin directory. A branch or tag is never followed later.
- poimen computes a **tree hash** of the installed plugin directory: the SHA-256 of a listing that has one line per file, sorted by its path relative to the plugin root (`/` as separator, UTF-8), with the executable bit and the SHA-256 of its content. A symlink, a path with `..` or a special file fails the install. `plugin.json` is one of the files.
- The **pin** is `{ source, commit, treeHash }` and is stored with the consent. A local directory or an archive has no commit; its pin is `{ source, treeHash }`.
- Before every start poimen computes the tree hash again. A mismatch does not start the plugin; it is shown as changed and needs consent, as a new install.
- An **update is a new pin**: poimen fetches the new commit, shows the old and the new commit, the new tree hash and every change of level, permission or contribution, and installs it only when the user confirms. Nothing updates on its own.
- A linked plugin (`poimen plugin link`) is under development and changes all the time; it has no pin, is marked as linked everywhere, and its consent is stored with the hash of `plugin.json` as before. Linking needs the CLI, so it is always an action of the user.

Some things are never a permission, whatever a manifest asks for: answering a consent or trust dialog, reading or changing the consent and trust stores, the settings and data of another plugin, and direct Tauri IPC. (Paperclip keeps such a list of forbidden capabilities.)

The names keep the form `<resource>:<action>`. Paperclip uses `<resource>.<action>` with about sixty capabilities, split into data read, data write, plugin state, runtime, agent tools and UI. poimen has no counterpart for three of its groups and does not plan one: tools that a plugin gives to agents, scheduled jobs and incoming webhooks. All three need a process that runs without the app.

### Lifecycle

Each context follows one state machine: `Dormant → Mounting → Ready`, and `Degraded` after three failed mounts within 5 minutes, with a cooldown before the next attempt.

- A **mount token** sent with each mount attempt and echoed in the ready message keeps a late message from a crashed attempt from promoting a new one.
- A **mailbox** holds messages that arrive while a context is mounting and delivers them on ready.
- Errors of one plugin are shown on that plugin, never as an app error.
- **Stopping** a plugin (disable, upgrade, uninstall, app exit) follows one order: the host sends `shutdown` to the worker, the worker has 5 s to finish, then the host terminates it. The views are closed first. Every call still open gets an error answer, so no caller hangs. (Paperclip: `shutdown`, 10 s, then SIGTERM and SIGKILL.)

### Themes without code

`type: "theme"` plugins contain only color schemes in the format of ADR 0002 and get no worker or view. They extend the scheme list of the settings. They are level 1: no consent dialog, but pinned like every install.

### Backends and remote spaces

Plugins run only in the app, never on a remote machine. They reach spaces, panes and agents only through host services that sit on the `Backend` trait (ADR 0003). The same plugin therefore works on the herdr backend, the poimen backend and remote spaces (#11). Plugins as separate processes (the herdr model) are out of scope.

## Consequences

- New built-in features stop extending closed unions in core files. The contribution registry has to be introduced first, and existing features (GitHub, changes, flow, deliver, settings) have to move onto it. This is the largest part of the work and pays off even without a single external plugin.
- Third parties can write plugins in any web stack without Node, Rust or a poimen build.
- The app has to get a CSP, a URI scheme handler, a router, a consent store and a lifecycle manager. Each part needs tests of its security properties: no identity from the payload, path traversal, deny by default.
- Every host service exposed to plugins becomes public API. Changes to it need versioning (`minAppVersion`, an SDK package `@poimen/plugin-sdk` under MIT).
- Write permissions (`panes:write`, `process:spawn`) can steer agents. They come in a later stage than the read-only permissions.
- Authority levels let themes and schemes ship without a consent dialog, and keep the dialog for code meaningful. They can be built in order: level 1 first, level 4 last.
- The tree hash makes every changed file visible, including a changed script that keeps its manifest. Computing it costs a read of the plugin directory before each start; plugins are small, so this is accepted.
- The app webview loses its network for good, not only plugin frames. A frontend feature that wants a remote resource (an avatar, for example) has to fetch it in Rust. A test of the app keeps this true.
- macOS has no public switch for WebRTC; its replacement (a user script and the frame rule) has to hold in the spike, or level 3 and 4 stay off on macOS.
- The levels from 5 on (native companion, #1353) are left to their own ADR; this ADR only keeps them free. [ADR 0032](0032-browser-pane-for-agents.md) names the native companion as its first user.
- Code from `asyar-launcher` must not be copied. Contributors read the Asyar docs, not its host sources.
- Code from Paperclip may be read and used under its MIT license, with its copyright notice kept.
- Open before acceptance:
  - Should plugins receive agent events in the core format of agent-events, the same one the displays read?
  - Which icon set may plugins use?
  - Install from GitHub releases in version 1, or only from a local directory? Answered by #1010: from a repository pinned to a commit, or from a local directory or archive pinned by its tree hash.
  - The result of the network spike per platform (see the network section).
  - Exact idle timeout for views.

## Alternatives

- **No plugin system (stay with ADR 0005).** Every extension stays a poimen change. It is simpler, but nobody outside the poimen authors can extend the app, and core files keep growing.
- **Process plugins over stdio NDJSON**, like `docs/protocol.md` or the old herdr plugins. They would allow any language and could run on remote machines, but they need a runtime per machine. They also cannot render views, so poimen would need its own UI description language. Rejected for version 1. Paperclip runs its plugins this way, one Node worker per plugin, which fits a server that has Node anyway.
- **Dynamic `import()` of plugin bundles into the app window.** There would be no isolation: the plugin could reach Tauri IPC and the DOM directly, and its bundled SDK copy would clash with the app's. Asyar used this approach and replaced it with iframes for exactly these reasons. Paperclip's spec loads plugin UI this way today and names iframes as its later step for untrusted plugins.
- **WebAssembly components (for example wasmtime in Rust).** They give strong isolation and any language for logic, but they offer no UI, so views would still need iframes, and the plugin toolchain gets harder.
- **One consent path for every plugin.** A theme would ask for the same consent as a worker, and users learn to click it away. Replaced by the authority levels.
- **Consent tied to the SHA-256 of `plugin.json` only.** The code of a plugin could change without a new consent. Replaced by the tree hash of the pin.
- **Network isolation by CSP only.** DNS prefetch and WebRTC pass a CSP (Orca's finding). Kept as defense in depth, not as the boundary.
- **A separate child webview per plugin view** instead of an iframe, so only plugin views lose their network. Tauri 2 has multiple webviews per window only behind its `unstable` feature, the app gains nothing from network in its own webview, and the WebView2 browser arguments apply to the whole environment anyway. Kept as the fallback if the app frontend ever needs network of its own.
- **Reusing Asyar's code.** The host is GPL-3.0-only and incompatible with poimen's MIT license. The MIT SDK is bound to Asyar's services and brings little.
