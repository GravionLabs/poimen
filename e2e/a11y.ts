// The accessibility scan of the UI tests (#1920): axe and the contrast check of Helix (#2810) on a screen
// the test has opened. An axe violation of impact `serious` or `critical` fails, and so does a control
// that Helix finds below 3:1 (`control-contrast`, WCAG 1.4.11, which axe does not measure) or cannot
// measure (`control-not-measured`), unless `a11y-baseline.json` lists it (key `<screen>:<rule id>`:
// the number of elements per theme and the reason it stays). The baseline only shrinks: more elements
// fail, and so do fewer (stale) until the entry is lowered or removed.
import AxeBuilder from "@axe-core/playwright";
import { measureControlContrast } from "@gravionlabs/helix-lint/contrast";
import { expect, test, type Page } from "@playwright/test";
import baseline from "./a11y-baseline.json" with { type: "json" };

/** The scanned screens; each one is scanned by exactly one test per theme. */
export const SCREENS = [
  "start-page",
  "first-run-setup",
  "sidebar",
  "runs",
  "scripts",
  "command-palette",
  "settings",
  "shortcuts-dialog",
  "space-dialog",
  "pane-editor",
  "space-panel",
  "item-dialog",
  "github-pulls",
  "github-issues",
  "changes",
  "chat",
  "flow",
  "agent-board",
  "space-board",
  "file-preview",
  "space-overview",
  "tab-menu",
  "release-notes",
] as const;
export type Screen = (typeof SCREENS)[number];

export type Theme = "light" | "dark";
export type Baseline = Record<string, Partial<Record<Theme, number>> & { reason?: string }>;

/** One violated rule of a scan: the elements it was found on. */
export interface Found {
  id: string;
  help: string;
  targets: string[];
}

/** Runs axe on what the page shows and keeps the serious and critical violations. */
export async function violations(page: Page): Promise<Found[]> {
  const { violations } = await new AxeBuilder({ page }).analyze();
  return violations
    .filter((v) => v.impact === "serious" || v.impact === "critical")
    .map((v) => ({
      id: v.id,
      help: v.help,
      targets: v.nodes.map((node) => node.target.join(" ")),
    }));
}

/** Runs the contrast check of Helix on the controls the page shows. */
export async function faintControls(page: Page): Promise<Found[]> {
  const { failed, notMeasured } = await page.evaluate(measureControlContrast);
  const found: Found[] = [
    {
      id: "control-contrast",
      help: "A control has less than 3:1 against the surface behind it",
      targets: failed.map((c) => `${c.selector} (${c.color} on ${c.surface}, ${c.ratio}:1)`),
    },
    {
      id: "control-not-measured",
      help: "The contrast of a control could not be measured",
      targets: notMeasured.map((c) => `${c.selector} (${c.reason})`),
    },
  ];
  return found.filter((f) => f.targets.length > 0);
}

/** What differs between the violations of one screen and its baseline, one line each. */
export function compare(screen: string, theme: Theme, found: Found[], known: Baseline): string[] {
  const problems: string[] = [];
  for (const { id, help, targets } of found) {
    const allowed = known[`${screen}:${id}`]?.[theme] ?? 0;
    if (targets.length > allowed) {
      problems.push(
        `new: ${screen}:${id} (${theme}): ${targets.length} elements, baseline ${allowed}. ${help}\n` +
          targets.map((target) => `    ${target}`).join("\n"),
      );
    }
  }
  for (const [key, counts] of Object.entries(known)) {
    if (!key.startsWith(`${screen}:`)) continue;
    const allowed = counts[theme] ?? 0;
    const count = found.find((v) => `${screen}:${v.id}` === key)?.targets.length ?? 0;
    if (count < allowed) {
      problems.push(
        `stale: ${key} (${theme}): ${count} elements, baseline ${allowed}. Lower it in e2e/a11y-baseline.json.`,
      );
    }
  }
  return problems;
}

/**
 * Fails when the screen the page shows differs from the baseline, and in a test without the tag
 * `@theme`: the dark theme would skip that test and its scan.
 */
export async function expectAccessible(page: Page, screen: Screen): Promise<void> {
  const { tags, project } = test.info();
  expect(tags, "a test that scans for accessibility carries the tag @theme").toContain("@theme");
  const theme = project.name as Theme;
  const found = [...(await violations(page)), ...(await faintControls(page))];
  expect(compare(screen, theme, found, baseline as Baseline)).toEqual([]);
}
