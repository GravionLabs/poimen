// Vendored from GravionLabs/skills skills/shared/ratchet/scripts/run-ratchets.mts at 15da4c4cd0edcea87c212b01ac409a9d69c5bdb4.
// Do not edit: copy the file again from the installed `ratchet` skill (check-vendored-runner-ratchet.mts compares).
// end of vendor header
// Runs the ratchet scripts of a repository: every `check-*-ratchet.mts` of a directory, in parallel
// with a worker limit. The output of one script is printed as one block (no interleaving). Exit 1
// when any script fails, 2 on a usage error.
// Usage: node run-ratchets.mts [--dir scripts/ratchets] [--only <name>] [--workers <n>] [--base <ref>] [--init | --prune | --fix]
// Each baseline is compared with the same file at the merge base with the base branch (RATCHET_BASE
// for baseline.mts). Base: --base, else origin/$GITHUB_BASE_REF, else DELIVER_BASE, deliver.base of
// .agents/config.json, origin/release/next, origin/HEAD. --fix lowers stale baselines (not with CI set) and exits 1 once. No comparison for --init, --prune or a
// release pull request (GITHUB_HEAD_REF release/...).
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, realpathSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { availableParallelism } from 'node:os';
import * as path from 'node:path';

const PATTERN = /^check-(.+)-ratchet\.mts$/;

interface Options {
  dir: string;
  only?: string;
  workers: number;
  base?: string;
  pass: string[];
}

interface Outcome {
  name: string;
  code: number;
  output: string;
}

export function parseArgs(argv: string[]): Options {
  const o: Options = {
    dir: 'scripts/ratchets',
    workers: Math.max(1, Math.min(4, availableParallelism())),
    pass: [],
  };
  const value = (i: number, flag: string) => {
    if (i + 1 >= argv.length) throw new Error(`${flag} needs a value`);
    return argv[i + 1];
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--dir') o.dir = value(i++, a);
    else if (a === '--only') o.only = value(i++, a);
    else if (a === '--base') o.base = value(i++, a);
    else if (a === '--workers') {
      const n = Number(value(i++, a));
      if (!Number.isInteger(n) || n < 1) throw new Error('--workers needs a positive integer');
      o.workers = n;
    } else if (a === '--init' || a === '--prune' || a === '--fix') {
      if (!o.pass.includes(a)) o.pass.push(a);
    } else throw new Error(`unknown argument: ${a}`);
  }
  if (o.pass.length > 1) throw new Error('--init, --prune and --fix cannot be combined');
  return o;
}

export function discover(dir: string): string[] {
  return readdirSync(dir)
    .filter((f) => PATTERN.test(f))
    .sort();
}

function refExists(ref: string): boolean {
  try {
    execFileSync('git', ['rev-parse', '--verify', '--quiet', `${ref}^{commit}`], {
      stdio: 'ignore',
    });
    return true;
  } catch {
    return false;
  }
}

function configBase(): string | undefined {
  try {
    return JSON.parse(readFileSync('.agents/config.json', 'utf8'))?.deliver?.base || undefined;
  } catch {
    return undefined;
  }
}

/** The ref to compare baselines with, or undefined when no comparison runs. Throws when no base is available. */
export function resolveBase(
  opts: { base?: string; pass: string[] },
  env: NodeJS.ProcessEnv = process.env,
  exists: (ref: string) => boolean = refExists,
): string | undefined {
  if (opts.pass.some((f) => f !== '--fix')) return undefined;
  if ((env.GITHUB_HEAD_REF ?? '').startsWith('release/')) return undefined;
  const explicit = opts.base ?? (env.GITHUB_BASE_REF ? `origin/${env.GITHUB_BASE_REF}` : undefined);
  if (explicit) {
    if (exists(explicit)) return explicit;
    throw new Error(
      `base ${explicit} not found: fetch it (git fetch origin <base>; in CI actions/checkout with fetch-depth: 0)`,
    );
  }
  const tried: string[] = [];
  for (const c of [env.DELIVER_BASE, configBase(), 'release/next', 'HEAD'].map((b) =>
    b && b !== 'HEAD' && !b.startsWith('origin/') ? `origin/${b}` : b,
  )) {
    if (!c) continue;
    const ref = c === 'HEAD' ? 'origin/HEAD' : c;
    if (exists(ref)) return ref;
    tried.push(ref);
  }
  throw new Error(
    `no base branch to compare the baselines with (tried ${tried.join(', ')}): pass --base <ref> or fetch the base branch (git fetch origin <base>; in CI actions/checkout with fetch-depth: 0)`,
  );
}

function runOne(dir: string, file: string, pass: string[], base?: string): Promise<Outcome> {
  const name = file.match(PATTERN)![1];
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [path.join(dir, file), ...pass], {
      stdio: ['ignore', 'pipe', 'pipe'],
      env: base ? { ...process.env, RATCHET_BASE: base } : { ...process.env, RATCHET_BASE: '' },
    });
    let output = '';
    child.stdout.on('data', (d) => (output += d));
    child.stderr.on('data', (d) => (output += d));
    child.on('error', (e) => resolve({ name, code: 1, output: `${output}${e.message}\n` }));
    child.on('close', (code) => resolve({ name, code: code ?? 1, output }));
  });
}

function block(o: Outcome): string {
  const body = o.output.replace(/\s+$/, '');
  return `=== ratchet ${o.name}: ${o.code === 0 ? 'ok' : `FAILED (exit ${o.code})`} ===\n${body ? `${body}\n` : ''}`;
}

async function main(): Promise<number> {
  let opts: Options;
  try {
    opts = parseArgs(process.argv.slice(2));
  } catch (e) {
    console.error(`run-ratchets: ${(e as Error).message}`);
    return 2;
  }
  const dir = path.resolve(opts.dir);
  if (!existsSync(dir)) {
    console.error(`run-ratchets: directory not found: ${opts.dir}`);
    return 2;
  }
  let files = discover(dir);
  if (opts.only) {
    const want = opts.only.replace(/^check-/, '').replace(/-ratchet(\.mts)?$/, '');
    files = files.filter((f) => f.match(PATTERN)![1] === want);
    if (!files.length) {
      console.error(`run-ratchets: no ratchet named "${opts.only}" in ${opts.dir}`);
      return 2;
    }
  }
  if (!files.length) {
    console.error(`run-ratchets: no check-*-ratchet.mts in ${opts.dir}`);
    return 2;
  }

  let base: string | undefined;
  try {
    base = resolveBase(opts);
  } catch (e) {
    console.error(`run-ratchets: ${(e as Error).message}`);
    return 1;
  }

  const queue = [...files];
  const results: Outcome[] = [];
  const worker = async () => {
    for (let f = queue.shift(); f; f = queue.shift()) {
      const o = await runOne(dir, f, opts.pass, base);
      results.push(o);
      process.stdout.write(`${block(o)}\n`);
    }
  };
  await Promise.all(Array.from({ length: Math.min(opts.workers, files.length) }, worker));

  const failed = results.filter((r) => r.code !== 0).map((r) => r.name);
  console.log(`${results.length - failed.length}/${results.length} ratchets passed`);
  if (failed.length) {
    console.log(`Failed: ${failed.sort().join(', ')}. Each block above names the fix.`);
    if (results.some((r) => /^baseline lowered: /m.test(r.output)))
      console.log('Baselines were lowered: commit these files and run the gate again.');
    return 1;
  }
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href)
  process.exitCode = await main();
