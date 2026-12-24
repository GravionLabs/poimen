import { testCommands } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  testCommands(root),
  "start a process of a test with test_env::command(program, home) (src-tauri/test-support/test_env.rs), so it inherits no POIMEN_* or HERDR_* variable and not the user's home",
);
