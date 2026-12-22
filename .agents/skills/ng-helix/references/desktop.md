# Helix desktop

The frame of a desktop or Tauri app. Build the toolbar, activity bar and status bar from Helix; do not hand-build them. Inputs, outputs, slots and services: read [Helix App](https://github.com/GravionLabs/helix/blob/main/docs/HELIX-APP.md) and [Helix Tauri](https://github.com/GravionLabs/helix/blob/main/docs/HELIX-TAURI.md).

A project still on the replaced package `@gravionlabs/helix-desktop`: migrate it first with the [migration note](https://github.com/GravionLabs/helix/blob/main/docs/MIGRATION-helix-app.md).

- Check the packages: `npm ls @gravionlabs/helix-app @gravionlabs/helix-tauri`. Peers: `@angular/cdk` and `@gravionlabs/helix-ui`; a Tauri app also needs `@tauri-apps/api`.
- Styles, once and globally, in this order: `tokens.css` and `styles.css` of `@gravionlabs/helix-ui`, then `@gravionlabs/helix-app/styles.css` and `@gravionlabs/helix-app/frame.css`.
- Helix exports no window controls and no title bar component. `HxAppToolbar` is a drag region only: keep the native title bar and its buttons, or ask before building your own.

## Entry points

| Entry                          | What an app takes from it                                                                                                                                                                                  |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `@gravionlabs/helix-app`       | `HelixView`, `getHxPlatform`, `setHxPlatform`, `getHxPlatformKind`, `HxUpdateService`, `HX_UPDATE_BACKEND`, `provideHxAppInfo`                                                                             |
| `@gravionlabs/helix-app/frame` | `HxAppShell`, `HxAppToolbar`, `HxActivityBar`, `HxMobileShell`, `HxBottomBar`, `HxStatusBar`, `HxStatusItem`, `HxStatusPopover`, `HxStatusVersion`, `HxStatusZoom`, `HxStatusUpdate`, `HxStatusAppVersion` |
| `@gravionlabs/helix-tauri`     | `providePlatform`, `provideTauriUpdater`, `provideTauriAppInfo`, `isTauri`, `tauriUpdateBackend`; the only package that imports `@tauri-apps/*`                                                            |

- Pick the shell by platform, not by width: `getHxPlatformKind(getHxPlatform()) === 'mobile'` takes `hx-mobile-shell`.
- Without `provideTauriUpdater()` no update is ever found. It needs the Rust plugin `tauri-plugin-helix`, its permission and the updater config: see [the crate](https://github.com/GravionLabs/helix/blob/main/docs/HELIX-TAURI.md#the-crate-tauri-plugin-helix).
- `provideTauriAppInfo()` reads version and channel of the running app. `provideHxAppInfo()` is for an app that knows them before bootstrap.
- The app calls `HxUpdateService.start()`. An initializer that calls it comes after `provideTauriAppInfo()`. Angular does not await one initializer before it runs the next, so an initializer still sees the fallback channel `stable`, also for an RC build: call `start()` in the root component, which is created after all initializers have finished.

## Recipe: app shell with activity bar, version and update item

```ts
// main.ts
import { bootstrapApplication } from '@angular/platform-browser';
import {
  providePlatform,
  provideTauriAppInfo,
  provideTauriUpdater,
} from '@gravionlabs/helix-tauri';
import { App } from './app/app';

bootstrapApplication(App, {
  providers: [providePlatform(), provideTauriUpdater(), provideTauriAppInfo()],
});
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
  readonly items: HxActivityBarItem[] = [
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
