import {
  ApplicationConfig,
  inject,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from "@angular/core";
import { HxMessageService, provideHxTheme } from "@gravionlabs/helix-ui";
import { PrWatch } from "./core/pr-watch";
import { POIMEN_UPDATE_BACKEND_PROVIDER } from "./core/updater";
import { CloudRuns } from "./deliver/cloud-runs";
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
    // The checks of the pull request of a space (#995): a result is a notification and a sound.
    provideAppInitializer(() => void inject(PrWatch)),
    // The gh-aw runs on GitHub Actions (ADR 0038), read while the app runs.
    provideAppInitializer(() => void inject(CloudRuns)),
  ],
};
