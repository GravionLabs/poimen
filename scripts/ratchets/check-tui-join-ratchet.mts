import { tuiJoins } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  tuiJoins(root),
  "join the TUI thread with common::join_within (poimen-console/tests/common/mod.rs), so a TUI that does not end fails with its screen instead of hanging",
);
