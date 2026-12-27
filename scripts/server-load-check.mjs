// Compares one output of scripts/server-load.mjs with the limits of scripts/server-load-limits.json, for
// .github/workflows/server-load.yml. It prints a table of every number next to its limit (also into the job summary,
// GITHUB_STEP_SUMMARY) and exits with 1 when a number is above its limit, a host is lost or the output lacks a number.
// Usage: node scripts/server-load-check.mjs <output.json> [<limits.json>]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const DEFAULT_LIMITS = path.join(here, "server-load-limits.json");

/** A finite number of at least 0, else `undefined`. */
const amount = (n) => (Number.isFinite(n) && n >= 0 ? n : undefined);
/** A number above 0, else `undefined`: the script reads 0 bytes from a process that is gone. */
const size = (n) => (amount(n) > 0 ? n : undefined);

const METRICS = [
  {
    key: "memoryPerTerminalBytes",
    name: "Memory per terminal",
    needs: ["terminals", "memory.serverRssBytes", "memory.hostsPssBytes"],
    value: (r) =>
      (size(r?.memory?.serverRssBytes) + size(r?.memory?.hostsPssBytes)) / size(r?.terminals),
    show: (n) => `${(n / 1024 ** 2).toFixed(1)} MiB`,
  },
  {
    key: "inputP99Ms",
    name: "`terminal.input`, 99th percentile",
    needs: ["input.p99Ms"],
    value: (r) => amount(r?.input?.p99Ms),
    show: (n) => `${n} ms`,
  },
  {
    key: "adoptionSeconds",
    name: "Adoption after a restart",
    needs: ["adoption.seconds"],
    value: (r) => amount(r?.adoption?.seconds),
    show: (n) => `${n} s`,
  },
];

/** The limits of the file's content; a misspelled or unusable one throws rather than count as no limit. */
export function readLimits(file) {
  const limits = file?.limits;
  if (typeof limits !== "object" || limits === null) throw new Error("`limits` is missing");
  for (const [key, limit] of Object.entries(limits)) {
    if (!METRICS.some((m) => m.key === key)) throw new Error(`unknown limit ${key}`);
    if (limit !== null && size(limit) === undefined) {
      throw new Error(`limit ${key} is not a number above 0: ${JSON.stringify(limit)}`);
    }
  }
  return limits;
}

/**
 * The rows of the table and the reasons to fail. `result` is the output of the load script, or anything else (also
 * `undefined`) when there is none.
 */
export function compare(result, limits) {
  const rows = [];
  const failures = [];
  for (const metric of METRICS) {
    const value = metric.value(result);
    const limit = limits[metric.key] ?? undefined;
    const missing = !Number.isFinite(value);
    const above = !missing && limit !== undefined && value > limit;
    if (missing) failures.push(`${metric.name}: the output lacks ${metric.needs.join(" or ")}`);
    if (above) failures.push(`${metric.name} is above its limit`);
    rows.push({
      name: metric.name,
      value: missing ? "missing" : metric.show(value),
      limit: limit === undefined ? "no limit yet" : metric.show(limit),
      failed: missing || above,
    });
  }

  // A host is lost when the restarted server did not adopt its terminal, or when it was gone before that.
  const terminals = size(result?.terminals);
  const counts = [result?.adoption?.lost, result?.memory?.hosts, result?.adoption?.hostsAfter];
  const [lost, hosts, hostsAfter] = counts.map(amount);
  const unknown = [terminals, lost, hosts, hostsAfter].includes(undefined);
  const gone = unknown ? undefined : Math.max(lost, terminals - hosts, terminals - hostsAfter);
  if (unknown) {
    failures.push(
      "Lost hosts: the output lacks terminals, adoption.lost, memory.hosts or adoption.hostsAfter",
    );
  } else if (gone > 0) failures.push(`${gone} hosts lost`);
  rows.push({
    name: "Lost hosts",
    value: unknown ? "missing" : String(gone),
    limit: "0",
    failed: unknown || gone > 0,
  });
  return { rows, failures };
}

export function summary(result, { rows, failures }) {
  return [
    "## Server load",
    "",
    `Terminals: ${result?.terminals ?? "unknown"}, commit: ${result?.commit ?? "unknown"}`,
    "",
    "| Number | Measured | Limit | |",
    "| --- | --- | --- | --- |",
    ...rows.map((r) => `| ${r.name} | ${r.value} | ${r.limit} | ${r.failed ? "failed" : ""} |`),
    "",
    ...failures.map((f) => `- ${f}`),
  ].join("\n");
}

function main([output, limitsFile = DEFAULT_LIMITS]) {
  if (!output) {
    console.error("usage: node scripts/server-load-check.mjs <output.json> [<limits.json>]");
    return 2;
  }
  const limits = readLimits(JSON.parse(fs.readFileSync(limitsFile, "utf8")));
  let result;
  try {
    result = JSON.parse(fs.readFileSync(output, "utf8"));
  } catch (error) {
    console.error(`server-load-check: cannot read the output: ${error.message}`);
  }
  const compared = compare(result, limits);
  const text = summary(result, compared);
  console.log(text);
  if (process.env.GITHUB_STEP_SUMMARY) {
    fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);
  }
  return compared.failures.length ? 1 : 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = main(process.argv.slice(2));
}
