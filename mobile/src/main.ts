import { provideBrowserGlobalErrorListeners } from "@angular/core";
import { bootstrapApplication } from "@angular/platform-browser";
import { provideHxTheme } from "@gravionlabs/helix-ui";
import { App } from "./app/app";

bootstrapApplication(App, {
  providers: [provideBrowserGlobalErrorListeners(), provideHxTheme()],
}).catch((err) => console.error(err));
