// Vendored from GravionLabs/skills skills/shared/ratchet/scripts/baseline.mts at 15da4c4cd0edcea87c212b01ac409a9d69c5bdb4.
// Do not edit: copy the file again from the installed `ratchet` skill (check-vendored-runner-ratchet.mts compares).
// end of vendor header
// Baseline helper of a ratchet: the baseline file holds the grandfathered violations of one rule and
// can only shrink. Entry baseline: sorted violation keys, one per line. Count baseline: JSON object
// key → number. Current violations come from stdin (entry: one key per line; count: `key<TAB>count`
// per line) or from `--current <file>`.
import { existsSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import * as path from 'node:path';
import { pathToFileURL } from 'node:url';

export type Kind = 'entry' | 'count';
export type Counts = Record<string, number>;
export interface Result {
  ok: boolean;
  added: string[]; // new entry, or a count above the baseline
  stale: string[]; // entry gone, or a count below the baseline
  baseline: string[] | Counts; // what `--prune` writes
}

export function parseCurrent(kind: Kind, text: string): string[] | Counts {
  const lines = text.split(/\r?\n/).filter((l) => l.trim() !== '');
  if (kind === 'entry') return [...new Set(lines.map((l) => l.trim()))].sort();
  const counts: Counts = {};
  for (const line of lines) {
    const tab = line.lastIndexOf('\t');
    const n = tab < 0 ? NaN : Number(line.slice(tab + 1));
    if (!Number.isInteger(n) || n < 0) throw new Error(`count line needs "key<TAB>count": ${line}`);
    const key = line.slice(0, tab);
    counts[key] = (counts[key] ?? 0) + n;
  }
  return counts;
}

export function serialize(kind: Kind, data: string[] | Counts): string {
  if (kind === 'entry') {
    const list = [...(data as string[])].sort();
    return list.length ? `${list.join('\n')}\n` : '';
  }
  const sorted: Counts = {};
  for (const k of Object.keys(data).sort())
    if ((data as Counts)[k] > 0) sorted[k] = (data as Counts)[k];
  return `${JSON.stringify(sorted, null, 2)}\n`;
}

export function parseBaseline(kind: Kind, text: string): string[] | Counts {
  if (kind === 'entry') return parseCurrent('entry', text);
  const parsed = text.trim() === '' ? {} : JSON.parse(text);
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed))
    throw new Error('count baseline must be a JSON object');
  return parsed as Counts;
}

export function compare(
  kind: Kind,
  baseline: string[] | Counts,
  current: string[] | Counts,
): Result {
  const added: string[] = [];
  const stale: string[] = [];
  if (kind === 'entry') {
    const base = new Set(baseline as string[]);
    const cur = new Set(current as string[]);
    for (const k of cur) if (!base.has(k)) added.push(k);
    for (const k of base) if (!cur.has(k)) stale.push(k);
    return {
      ok: !added.length && !stale.length,
      added: added.sort(),
      stale: stale.sort(),
      baseline: [...base].filter((k) => cur.has(k)).sort(),
    };
  }
  const base = baseline as Counts;
  const cur = current as Counts;
  const pruned: Counts = {};
  for (const k of Object.keys(cur)) {
    if (cur[k] > (base[k] ?? 0)) added.push(`${k} (${base[k] ?? 0} -> ${cur[k]})`);
  }
  for (const k of Object.keys(base)) {
    const now = cur[k] ?? 0;
    if (now < base[k]) stale.push(`${k} (${base[k]} -> ${now})`);
    if (Math.min(now, base[k]) > 0) pruned[k] = Math.min(now, base[k]);
  }
  return {
    ok: !added.length && !stale.length,
    added: added.sort(),
    stale: stale.sort(),
    baseline: pruned,
  };
}

function git(args: string[]): string {
  return execFileSync('git', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
}

/** `old path → new path` of the files the working tree renamed against `mergeBase` (`git diff -M`). */
export function renamedPaths(mergeBase: string): Array<[string, string]> {
  const parts = git(['diff', '-M', '-z', '--name-status', mergeBase]).split('\0');
  const out: Array<[string, string]> = [];
  for (let i = 0; i < parts.length; i++) {
    const status = parts[i];
    if (!status) continue;
    if (status[0] === 'R' || status[0] === 'C') {
      if (status[0] === 'R') out.push([parts[i + 1], parts[i + 2]]);
      i += 2;
    } else i += 1;
  }
  return out;
}

/** Entries or counts of `current` that grew against `base`; a key under a renamed path is compared with its old key. */
export function growth(
  kind: Kind,
  base: string[] | Counts,
  current: string[] | Counts,
  renames: Array<[string, string]>,
): string[] {
  const oldKeys = (key: string): string[] => [
    key,
    ...renames
      .filter(([, to]) => key.startsWith(to))
      .map(([from, to]) => from + key.slice(to.length)),
  ];
  const grew: string[] = [];
  if (kind === 'entry') {
    const known = new Set(base as string[]);
    for (const k of current as string[]) if (!oldKeys(k).some((o) => known.has(o))) grew.push(k);
  } else {
    const b = base as Counts;
    const c = current as Counts;
    for (const k of Object.keys(c)) {
      const was = Math.max(0, ...oldKeys(k).map((o) => b[o] ?? 0));
      if (c[k] > was) grew.push(`${k} (${was} -> ${c[k]})`);
    }
  }
  return grew.sort();
}

/** Growth of the baseline file against the same file at the merge base with `baseRef`; throws when no base is available. */
export function growthAgainstBase(kind: Kind, file: string, baseRef: string): string[] {
  let mergeBase: string;
  try {
    mergeBase = git(['merge-base', baseRef, 'HEAD']).trim();
  } catch {
    throw new Error(
      `ratchet: no merge base with ${baseRef}: fetch the base branch with its history (git fetch origin <base>, in CI actions/checkout with fetch-depth: 0)`,
    );
  }
  const top = git(['rev-parse', '--show-toplevel']).trim();
  const rel = path
    .relative(realpathSync(top), realpathSync(path.dirname(path.resolve(file))))
    .split(path.sep);
  const repoPath = [...rel, path.basename(file)].filter(Boolean).join('/');
  let baseText: string;
  try {
    baseText = git(['show', `${mergeBase}:${repoPath}`]);
  } catch {
    return []; // the file is new: a new ratchet with its first baseline
  }
  return growth(
    kind,
    parseBaseline(kind, baseText),
    parseBaseline(kind, readFileSync(file, 'utf8')),
    renamedPaths(mergeBase),
  );
}

export function report(r: Result, file: string): string {
  const out: string[] = [];
  if (r.added.length) {
    out.push(`New violations (not in ${file}):`, ...r.added.map((a) => `  + ${a}`));
    out.push(
      'Fix the violation. A new baseline entry or a higher count needs reviewer sign-off: never add one just to get green. The check compares the baseline file with the base branch; the owner merges a pull request that grows a baseline by hand.',
    );
  }
  if (r.stale.length) {
    out.push(
      `Stale baseline (fixed since ${file} was written):`,
      ...r.stale.map((s) => `  - ${s}`),
    );
    out.push(
      `Lower the baseline in this change: run the gate with --fix (run-ratchets.mts), or this script with --prune, to remove stale entries and lower counts.`,
    );
  }
  return out.join('\n');
}

function usage(): string {
  return 'usage: node baseline.mts --baseline <file> --kind entry|count [--current <file>] [--init | --prune | --fix]  (current violations on stdin unless --current)';
}

export function main(argv: string[], stdin: () => string): number {
  const opt: Record<string, string | boolean> = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--init' || a === '--prune' || a === '--fix') opt[a.slice(2)] = true;
    else if (a === '--baseline' || a === '--kind' || a === '--current')
      opt[a.slice(2)] = argv[++i] ?? '';
    else {
      console.error(`unknown argument: ${a}\n${usage()}`);
      return 2;
    }
  }
  const kind = opt.kind as Kind;
  const file = opt.baseline as string;
  if (
    !file ||
    (kind !== 'entry' && kind !== 'count') ||
    Number(!!opt.init) + Number(!!opt.prune) + Number(!!opt.fix) > 1
  ) {
    console.error(usage());
    return 2;
  }
  try {
    const current = parseCurrent(
      kind,
      typeof opt.current === 'string' ? readFileSync(opt.current, 'utf8') : stdin(),
    );
    if (opt.init) {
      if (existsSync(file)) {
        console.error(
          `baseline ${file} exists: --init never overwrites it. Lower it with --prune; to replace it, delete the file first (the comparison with the base branch judges the new one).`,
        );
        return 1;
      }
      writeFileSync(file, serialize(kind, current));
      console.log(`baseline written: ${file}`);
      return 0;
    }
    if (!existsSync(file)) {
      console.error(
        `no baseline ${file}: run with --init to create it from the current violations`,
      );
      return 2;
    }
    const result = compare(kind, parseBaseline(kind, readFileSync(file, 'utf8')), current);
    const baseRef = process.env.RATCHET_BASE;
    const grew = !opt.prune && baseRef ? growthAgainstBase(kind, file, baseRef) : [];
    if (grew.length) {
      console.error(
        `Baseline grew against ${baseRef} (${file}):`,
        ...grew.map((g) => `\n  + ${g}`),
        '\nA new baseline entry or a higher count is never accepted from the branch: fix the violation. An intended growth is merged by the owner by hand.',
      );
      if (!result.ok) console.error(report(result, file));
      return 1;
    }
    if (opt.prune) {
      writeFileSync(file, serialize(kind, result.baseline));
      if (result.added.length) {
        console.error(report({ ...result, stale: [] }, file));
        return 1;
      }
      console.log(`baseline pruned: ${file}`);
      return 0;
    }
    if (opt.fix && result.stale.length && !process.env.CI) {
      writeFileSync(file, serialize(kind, result.baseline));
      console.error(
        `baseline lowered: ${file}\n  ${result.stale.join('\n  ')}\nCommit these files and run the gate again.`,
      );
      if (result.added.length) console.error(report({ ...result, stale: [] }, file));
      return 1;
    }
    if (result.ok) {
      console.log('ratchet ok');
      return 0;
    }
    console.error(report(result, file));
    return 1;
  } catch (e) {
    console.error((e as Error).message);
    return 2;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  process.exitCode = main(process.argv.slice(2), () => readFileSync(0, 'utf8'));
}
