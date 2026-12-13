import { testServerStarts } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  testServerStarts(root),
  "never start or stop the real server in a test: use a fake Runner, or serve your own server in a ServerDir",
);
