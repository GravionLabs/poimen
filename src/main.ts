import { bootstrapApplication } from "@angular/platform-browser";
import { provideHxAppInfo } from "@gravionlabs/helix-app";
import { App } from "./app/app";
import { appConfig } from "./app/app.config";
import { readAppInfo } from "./app/core/app-info";
import { TauriBridge } from "./app/core/tauri";

readAppInfo(new TauriBridge())
  .then(({ version, channel }) =>
    bootstrapApplication(App, {
      ...appConfig,
      providers: [...appConfig.providers, provideHxAppInfo({ version, channel })],
    }),
  )
  .catch((err) => console.error(err));
