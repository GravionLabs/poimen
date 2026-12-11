# Helix app

The frame of a desktop or Tauri app, from the [Helix App guide](https://github.com/GravionLabs/helix/blob/release/next/docs/HELIX-APP.md) and the public APIs of Helix `release/next`. Build the toolbar, activity bar and status bar from these; do not hand-build them.

- Check the package: `npm ls @gravionlabs/helix-app`. Peers: `@angular/cdk`, `@gravionlabs/helix-ui`.
- Styles, once and globally: `@gravionlabs/helix-ui/tokens.css`, then `@gravionlabs/helix-app/styles.css`, and `@gravionlabs/helix-app/frame.css` when the app imports from `@gravionlabs/helix-app/frame`.
- `@gravionlabs/helix-app` imports nothing from `@tauri-apps/*`: the main entry has the view contract, the platform switch, the settings, the update service and the app info; `/frame` has the frame components. Tauri bindings are a package of their own, `@gravionlabs/helix-tauri` (peer `@tauri-apps/api`).
- Helix exports no window controls and no title bar component. `HxAppToolbar` is a drag region only: keep the native title bar and its buttons, or ask before building your own.

## Shell: `@gravionlabs/helix-app/frame`

| Selector          | Class           | Inputs (`[(x)]` two-way)                                                                                                        | Outputs, slots                                                                                  |
| ----------------- | --------------- | ------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `hx-app-shell`    | `HxAppShell`    | `[(sidebarWidth)]`, `[(collapsed)]`, `[(activeId)]`, `minWidth`, `maxWidth`, `fixedWidth`, `[(bottomOpen)]`, `[(bottomHeight)]` | `(sidebarChange)`; slots `toolbar`, `activity`, `sidebar`, `panel`, `bottom`, `status`, default |
| `hx-app-toolbar`  | `HxAppToolbar`  | `windowButtonsInset` (room for the macOS window buttons)                                                                        | slots `start`, `centre`, `end`                                                                  |
| `hx-activity-bar` | `HxActivityBar` | `items`, `activeId`, `expanded`, `label`                                                                                        | `(selected)` (the id)                                                                           |
| `hx-mobile-shell` | `HxMobileShell` | `items`, `[(activeId)]`, `[(drawerOpen)]`, `heading`, `menuLabel`, `closeLabel`, `barLabel`                                     | slots `drawer`, `end`, default                                                                  |
| `hx-bottom-bar`   | `HxBottomBar`   | `items` (first five), `activeId`, `label`                                                                                       | `(selected)`                                                                                    |

- `HxAppShell` methods: `selectView(id)` (the active view again collapses the sidebar), `showView(id)` (never collapses), `toggleBottom()`. The app puts the view of `activeId` into the sidebar; the default slot takes its own tab layout.
- `HxMobileShell.chooseView(id)` activates a view and closes the drawer.
- `HelixView` (interface, main entry): `id`, `label`, `icon` (`TemplateRef` or icon class name), `placement` (`sidebar`, `tab`), `position` (`top`, `bottom`). Activity and bottom bar items take `id`, `label`, `icon`, `position`, plus `kind` (`view`, `action`) and `badge`.
- Main entry: `getHxPlatform()` reads `data-platform` of the root element (`web` when absent), `setHxPlatform(p)` sets it before the first render. Pick the shell by platform, not by width: `getHxPlatformKind(getHxPlatform()) === 'mobile'` takes `hx-mobile-shell`.

## Status bar: `@gravionlabs/helix-app/frame`

| Selector            | Class                         | Inputs (`[(x)]` two-way)                                                                                                                  | Outputs     |
| ------------------- | ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ----------- |
| `hx-status-bar`     | `HxStatusBar`                 | none; items take `slot="start"` or `slot="end"`                                                                                           |             |
| `hx-status-item`    | `HxStatusItem`                | `kind` (`text`, `button`), `title`, `ariaLabel`, `disabled`, `tone` (`neutral`, `warn`, `error`, `accent`), `announce`, `[(popoverOpen)]` | `(pressed)` |
| `[hxStatusPopover]` | `HxStatusPopover` (directive) | none; content of the popover of a `kind="button"` item                                                                                    |             |
| `hx-status-version` | `HxStatusVersion`             | `version` (required), `channel` (badge)                                                                                                   |             |
| `hx-status-zoom`    | `HxStatusZoom`                | `[(value)]` (percent), `min`, `max`, `step`, `reset`                                                                                      |             |

- Several conditional items need one root with the slot: `<ng-container ngProjectAs="[slot=end]">` inside the `@if`.

## Updates and app info: `@gravionlabs/helix-app`

- `provideHxAppInfo({ version, channel? })`; a `-rc` version gives channel `rc`.
- `HxUpdateService`: `state()` (`idle`, `checking`, `current`, `available`, `installing`, `error`), `start()` (one check, none on an RC build), `check({ manual: true })`, `installAndRestart()`. The app calls `start()`.
- `HX_UPDATE_BACKEND`: `noopUpdateBackend` unless provided; `provideTauriUpdater()` sets the Tauri one, an app with its own update commands or a test provides its own `HxUpdateBackend`.
- From `/frame`: `HxStatusUpdate` (`<hx-status-update />`): the update state with "Install and restart" in a popover. Hidden on mobile, and while idle or current unless `alwaysVisible`. `HxStatusAppVersion` (`<hx-status-app-version />`): version and RC badge from `provideHxAppInfo()`.

## Tauri: `@gravionlabs/helix-tauri`

- `providePlatform()` sets `data-platform` at startup. `isTauri()` is true inside a Tauri webview.
- `readTauriVersion(fallback)` reads the version, with the fallback outside Tauri.
- `provideTauriUpdater()` calls the commands of the Rust plugin `tauri-plugin-helix`, which the app registers. Without it and without an own `HX_UPDATE_BACKEND` no update is ever found.

## Recipe: app shell with activity bar, version and update item

```ts
// main.ts
import { bootstrapApplication } from '@angular/platform-browser';
import { provideHxAppInfo } from '@gravionlabs/helix-app';
import { providePlatform, provideTauriUpdater, readTauriVersion } from '@gravionlabs/helix-tauri';
import { App } from './app/app';

readTauriVersion('0.0.0').then((version) =>
  bootstrapApplication(App, {
    providers: [providePlatform(), provideTauriUpdater(), provideHxAppInfo({ version })],
  }),
);
```

```ts
// app/app.ts
import { Component, inject, signal } from '@angular/core';
import { HxUpdateService } from '@gravionlabs/helix-app';
import {
  HxActivityBar,
  type HxActivityBarItem,
  HxAppShell,
  HxStatusAppVersion,
  HxStatusBar,
  HxStatusUpdate,
} from '@gravionlabs/helix-app/frame';

@Component({
  selector: 'app-root',
  imports: [HxAppShell, HxActivityBar, HxStatusBar, HxStatusAppVersion, HxStatusUpdate],
  templateUrl: './app.html',
})
export class App {
  readonly viewId = signal<string | null>('files');
  readonly items: readonly HxActivityBarItem[] = [
    { id: 'files', label: 'Files', icon: 'icon-files', position: 'top' },
    { id: 'settings', label: 'Settings', icon: 'icon-settings', position: 'bottom' },
  ];

  constructor() {
    void inject(HxUpdateService).start();
  }
}
```

```html
<!-- app/app.html -->
<hx-app-shell #shell [(activeId)]="viewId">
  <hx-activity-bar
    slot="activity"
    [items]="items"
    [activeId]="shell.activeId()"
    [expanded]="!shell.collapsed()"
    (selected)="shell.selectView($event)"
  />
  <nav slot="sidebar"><!-- the view of viewId() --></nav>
  <main><!-- content --></main>
  <hx-status-bar slot="status">
    <hx-status-update slot="end" />
    <hx-status-app-version slot="end" />
  </hx-status-bar>
</hx-app-shell>
```
