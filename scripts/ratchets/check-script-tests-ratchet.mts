import { scriptTests } from "./checks.mjs";
import { forbid, root } from "./ratchet.mts";

forbid(
  scriptTests(root),
  "run the test in a workflow (node --test or bash in a `run:`), or add it to SCRIPT_TEST_EXCEPTIONS in scripts/ratchets/checks.mjs with the reason; remove an exception whose file is gone",
);
