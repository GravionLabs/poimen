import {
  ApplicationConfig,
  inject,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from "@angular/core";
import { HxMessageService, provideHxTheme } from "@gravionlabs/helix-ui";
import { PrWatch } from "./core/pr-watch";
import { PullWatch } from "./core/pull-watch";
import { POIMEN_RELEASE_NOTES_PROVIDERS } from "./core/release-notes";
import { POIMEN_UPDATE_BACKEND_PROVIDER } from "./core/updater";
import { provideCloudRuns } from "./deliver/cloud-runs-start";
import { provideAppearanceSettings } from "./settings-view/appearance-settings";

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideHxTheme(),
    // The frame of the settings tab (#1412) with helix's Appearance page, its values in config.json
    // (#1413); poimen registers its other pages in settings-view/*-settings.ts.
    provideAppearanceSettings(),
    HxMessageService,
    POIMEN_UPDATE_BACKEND_PROVIDER,
    POIMEN_RELEASE_NOTES_PROVIDERS,
    // The checks of the pull request of a space (#995): a result is a notification and a sound.
    provideAppInitializer(() => void inject(PrWatch)),
    // The watches of the server on pull requests (#2583): the switch and the marks show them.
    provideAppInitializer(() => inject(PullWatch).start()),
    // The gh-aw runs on GitHub Actions (ADR 0038), read while the app runs.
    provideCloudRuns(),
  ],
};
