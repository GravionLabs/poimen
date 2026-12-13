import { testPatterns } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet(
  "test-patterns",
  testPatterns(root),
  "wait on a condition, not on time; give a skipped test an issue number (#123)",
);
