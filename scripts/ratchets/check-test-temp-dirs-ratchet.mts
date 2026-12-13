import { tempDirLeaks } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "test-temp-dirs",
  tempDirLeaks(root),
  "create the directory with tempfile::TempDir (ServerDir when a server runs in it) and keep the guard alive; it removes the directory on drop, also when the test panics (docs/agents/tests.md)",
);
