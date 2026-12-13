// The vendored runner (run-ratchets.mts, baseline.mts) equals the installed `ratchet` skill, so a rule added to the
// shared runner reaches this repository. Without an installed skill (CI) there is nothing to compare.
import os from "node:os";
import path from "node:path";
import { vendorDifferences } from "./checks.mjs";
import { root } from "./ratchet.mts";

const installed = [root, os.homedir()].flatMap((base) =>
  [".agents", ".claude"].map((dir) => path.join(base, dir, "skills/ratchet/scripts")),
);
const found = vendorDifferences(import.meta.dirname, installed);
if (found.length > 0) {
  console.error(
    `${found.join("\n")}\nFix: copy the file from the skill below the vendor header and name its source commit there (or update an older skill).`,
  );
  process.exitCode = 1;
}
