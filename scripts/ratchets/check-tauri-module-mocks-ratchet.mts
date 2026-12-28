// Specs that mock a module of @tauri-apps instead of providing the fake bridge (src/testing/fake-tauri-bridge.ts).
import { tauriModuleMocks } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "tauri-module-mocks",
  tauriModuleMocks(root),
  "provide TauriBridge with FakeTauriBridge (src/testing/fake-tauri-bridge.ts), see docs/agents/tests.md",
);
