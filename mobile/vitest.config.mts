import { defineConfig } from "vitest/config";
import root from "../vitest.config.mts";

// The plugins of the desktop app's config (the inlining of `templateUrl`); the root config also
// runs these specs, so `pnpm test` at the root covers both apps.
export default defineConfig({
  plugins: root.plugins,
  test: {
    include: ["src/**/*.spec.ts"],
    environment: "node",
    setupFiles: ["./vitest.setup.ts"],
  },
});
