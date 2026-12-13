// Lint probe (#1918): a warning only, no error. `pnpm lint` ignores this folder; src/testing/lint-probe.spec.ts runs each tool with its warning flag on it.
export function label(n: unknown): string {
  return `${n}`;
}
