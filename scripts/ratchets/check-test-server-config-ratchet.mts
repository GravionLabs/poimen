import { testServerConfigs } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "test-server-config",
  testServerConfigs(root),
  "take the config of a test server from server_dir.rs: `dir.config()`, or `Config { home: Some(home), ..dir.config() }` for what differs (docs/agents/tests/environment.md)",
);
