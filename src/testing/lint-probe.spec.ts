import { execFileSync } from "node:child_process";
import { ESLint } from "eslint";
import { readFileSync } from "node:fs";
import { helixAllow as eslintAllow } from "@gravionlabs/helix-lint/eslint";
import { helixAllow as stylelintAllow } from "@gravionlabs/helix-lint/stylelint";
import stylelint from "stylelint";
import { describe, expect, it } from "vitest";

/**
 * #1052: oxlint runs the Angular class rules through an alpha JS plugin and ESLint the template
 * rules. `lint-probe/` holds deliberate violations (left out of `pnpm lint`); this spec lints it and
 * expects every rule id, so a JS plugin or config regression fails here instead of linting nothing.
 */
const PROBE = "src/testing/lint-probe";

interface OxlintReport {
  diagnostics: { code: string; filename: string; severity: string }[];
}

function oxlint(): OxlintReport["diagnostics"] {
  let out: string;
  try {
    out = execFileSync("node_modules/.bin/oxlint", ["-f", "json", PROBE], { encoding: "utf8" });
  } catch (error) {
    // oxlint exits 1 when it reports errors; the report is still on stdout.
    out = (error as { stdout: string }).stdout;
  }
  return (JSON.parse(out) as OxlintReport).diagnostics;
}

describe("lint probe", () => {
  it("oxlint reports the Angular class violations and the inline template", () => {
    // warning-only.ts is the #1918 warning probe, covered by its own test below.
    const codes = oxlint()
      .filter((d) => !d.filename.endsWith("warning-only.ts"))
      .map((d) => `${d.filename.replace(`${PROBE}/`, "")} ${d.code}`);
    expect(codes.sort()).toEqual([
      "inline-template.component.ts poimen(no-inline-template)",
      "probe.component.ts @angular-eslint(component-selector)",
      "probe.component.ts @angular-eslint(no-empty-lifecycle-method)",
      "probe.component.ts @angular-eslint(no-output-on-prefix)",
      "probe.component.ts @angular-eslint(prefer-inject)",
      "probe.component.ts @angular-eslint(use-lifecycle-interface)",
    ]);
  });

  it("ESLint reports the template violations", async () => {
    const [result] = await new ESLint({ ignore: false }).lintFiles([
      `${PROBE}/probe.component.html`,
    ]);
    expect(result.messages.map((m) => m.ruleId).sort()).toEqual([
      "@angular-eslint/template/alt-text",
      "@angular-eslint/template/click-events-have-key-events",
      "@angular-eslint/template/interactive-supports-focus",
      "helix/button-look",
      "helix/form-directive",
      "helix/no-raw-control",
      "helix/one-primary-button",
    ]);
  });

  it("Stylelint reports the helix-lint preset violations (#1367)", async () => {
    const { results } = await stylelint.lint({ files: `${PROBE}/*.css`, ignorePath: [] });
    const rules = results.flatMap((r) => r.warnings.map((w) => w.rule));
    expect(rules.sort()).toEqual([
      "color-no-hex",
      "declaration-property-value-allowed-list",
      "property-disallowed-list",
      "selector-disallowed-list",
    ]);
  });

  it("every allowlist entry names a reason; an entry without one throws (#1367)", () => {
    const allow = JSON.parse(readFileSync("scripts/lint/helix-allow.json", "utf8")) as {
      eslint: { files: string[]; rules: string[]; reason: string }[];
      stylelint: { files: string[]; rules: string[]; reason: string }[];
    };
    for (const entry of [...allow.eslint, ...allow.stylelint]) {
      expect(entry.reason.trim().length).toBeGreaterThan(10);
    }
    const bare = { files: ["src/**"], rules: ["helix/no-raw-control"] } as never;
    expect(() => eslintAllow(bare)).toThrow();
    expect(() => stylelintAllow(bare)).toThrow();
  });
});

/**
 * #1918: a warning fails `pnpm lint`. `warning-only.*` holds one warning per tool and no error. The
 * flags are written out: the first test fails when one leaves the lint script, the second when a
 * tool stops failing on a warning with its flag.
 */
describe("warnings fail the lint gate (#1918)", () => {
  it("the lint script passes each tool's warning flag", () => {
    const { scripts } = JSON.parse(readFileSync("package.json", "utf8")) as {
      scripts: Record<string, string>;
    };
    expect(scripts["lint"]).toContain("oxlint --deny-warnings ");
    expect(scripts["lint"]).toContain('eslint "**/*.html" --max-warnings 0');
    expect(scripts["lint"]).toContain('stylelint "src/**/*.css" --max-warnings 0');
  });

  // Exit status of a run: 0 when it passes, the tool's non-zero status when it fails.
  function status(bin: string, args: string[]): number {
    try {
      execFileSync(`node_modules/.bin/${bin}`, args, { stdio: "ignore" });
      return 0;
    } catch (error) {
      return (error as { status: number }).status;
    }
  }

  it("oxlint, ESLint and Stylelint pass the warning-only probe without their flag", () => {
    expect(status("oxlint", [`${PROBE}/warning-only.ts`])).toBe(0);
    expect(
      status("eslint", [
        "--no-config-lookup",
        "--rule",
        '{"no-debugger":"warn"}',
        `${PROBE}/warning-only.js`,
      ]),
    ).toBe(0);
    expect(
      status("stylelint", [
        "--config",
        `${PROBE}/warning-only.stylelintrc.json`,
        `${PROBE}/warning-only.css`,
      ]),
    ).toBe(0);
  });

  it("oxlint, ESLint and Stylelint fail on a warning with their flag", () => {
    expect(status("oxlint", ["--deny-warnings", `${PROBE}/warning-only.ts`])).not.toBe(0);
    expect(
      status("eslint", [
        "--no-config-lookup",
        "--max-warnings",
        "0",
        "--rule",
        '{"no-debugger":"warn"}',
        `${PROBE}/warning-only.js`,
      ]),
    ).not.toBe(0);
    expect(
      status("stylelint", [
        "--max-warnings",
        "0",
        "--config",
        `${PROBE}/warning-only.stylelintrc.json`,
        `${PROBE}/warning-only.css`,
      ]),
    ).not.toBe(0);
  });
});
