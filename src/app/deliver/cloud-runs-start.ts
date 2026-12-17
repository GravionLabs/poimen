import { Injector, inject, provideAppInitializer, type EnvironmentProviders } from "@angular/core";

/**
 * Starts {@link CloudRuns} and its notifications with the app without waiting for it. The dynamic import keeps the reader out
 * of the first bundle, which is at its budget: import nothing of `./cloud-runs` here, nor in eager code.
 */
export function provideCloudRuns(): EnvironmentProviders {
  return provideAppInitializer(() => {
    const injector = inject(Injector);
    // The watcher reads `CloudRuns`, which starts it too.
    void import("../core/cloud-run-watch").then((m) => injector.get(m.CloudRunWatch));
  });
}
