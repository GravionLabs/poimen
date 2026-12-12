// What every check-*-ratchet.mts of this repository shares: the repository root and the two kinds of check.
// The rules are in checks.mjs; the baseline handling is the vendored baseline.mts.
import path from "node:path";
import { main } from "./baseline.mts";

export const root = path.resolve(import.meta.dirname, "../..");

const lines = (found: Map<string, number>) =>
  [...found].map(([key, count]) => `${key}\t${count}`).join("\n");

/**
 * A count ratchet: compares `found` with `baselines/<name>.json`, the one allowlist of its rule. `run-ratchets.mts`
 * passes `--init`, `--prune` and `--fix`, and sets `RATCHET_BASE` to fail a baseline raised against the base branch.
 */
export function ratchet(name: string, found: Map<string, number>, fix: string): void {
  const file = path.join(import.meta.dirname, "baselines", `${name}.json`);
  const argv = ["--baseline", file, "--kind", "count", ...process.argv.slice(2)];
  process.exitCode = main(argv, () => lines(found));
  if (process.exitCode !== 0) console.error(`Fix: ${fix}`);
}

/** A check without a baseline: everything in `found` fails. */
export function forbid(found: Map<string, number>, fix: string): void {
  if (found.size === 0) return;
  console.error(`${lines(found)}\nFix: ${fix}`);
  process.exitCode = 1;
}
