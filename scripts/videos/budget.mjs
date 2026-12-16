// The size budget of the rendered videos (#2012): the site ships them, so a tour that grows fails the run
// instead of slowing every page that shows it. `node scripts/videos/budget.mjs <file...>` checks files.
import { statSync } from "node:fs";
import { basename, extname } from "node:path";
import { pathToFileURL } from "node:url";

const MB = 1024 * 1024;

/** The most bytes a video may have, by extension. */
export const BUDGETS = { ".webm": 3 * MB, ".mp4": 3 * MB, ".gif": 6 * MB };

const mb = (bytes) => `${(bytes / MB).toFixed(1)} MB`;

/**
 * The files of `entries` (`{ file, bytes }`) over their budget, one message each; empty when all fit. A file
 * with an extension that has no budget is a message too, so a new format cannot slip through unchecked.
 */
export function overBudget(entries) {
  const messages = [];
  for (const { file, bytes } of entries) {
    const budget = BUDGETS[extname(file).toLowerCase()];
    if (budget === undefined) messages.push(`${basename(file)}: no budget for this format`);
    else if (bytes > budget)
      messages.push(`${basename(file)}: ${mb(bytes)} exceeds the budget of ${mb(budget)}`);
  }
  return messages;
}

/** Checks the files on disk; resolves with the messages of `overBudget`. */
export function checkFiles(files) {
  return overBudget(files.map((file) => ({ file, bytes: statSync(file).size })));
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const messages = checkFiles(process.argv.slice(2));
  for (const m of messages) console.error(m);
  process.exit(messages.length ? 1 : 0);
}
