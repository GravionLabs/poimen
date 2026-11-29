import type { TemplateRef } from "@angular/core";
import {
  type HxSettingsGroup,
  type HxSettingsPage,
  type HxSettingsRegistry,
} from "@gravionlabs/helix-desktop";
import { SETTINGS_GROUPS } from "./settings-categories";

/** poimen's own groups; "Appearance & Behavior" and "General" are helix's (listed first and last). */
export const POIMEN_SETTINGS_GROUPS: readonly HxSettingsGroup[] = [
  { id: "workspace", title: "Workspace", order: 100 },
  { id: "backend", title: "Backend", order: 200 },
];

/** Pages with tables or editors that need more than the shared page width (1200px instead of 800px). */
export const WIDE_SETTINGS_PAGES: ReadonlySet<string> = new Set([
  "machines",
  "spaces",
  "keyboard",
  "snippets",
  "palette",
  "schedules",
  "layouts",
]);

/** Retired page ids, mapped to the page that now holds their settings (persisted selections, deep links). */
export const RETIRED_SETTINGS_PAGES: readonly (readonly [string, string])[] = [
  ["color-scheme", "appearance"],
  // The page was named after herdr, the former backend (#174).
  ["herdr", "server"],
  // "New space layout" is the layout `default` of the Layouts page (#855).
  ["space-layout", "layouts"],
];

/**
 * The current pages as helix pages: one section with one `custom` item each, whose id is the page id
 * and whose keywords are the former `labels[]` (the search cannot read the template). `content` renders
 * the page and gets the item as `$implicit`. Pages keep the order of `SETTINGS_GROUPS`; "appearance"
 * replaces helix's own Appearance page until #1413.
 */
export function settingsPages(content: () => TemplateRef<unknown>): HxSettingsPage[] {
  return SETTINGS_GROUPS.flatMap((group) =>
    group.pages.map((page, index): HxSettingsPage => {
      const sections = [
        {
          id: "content",
          items: [
            {
              id: page.id,
              kind: "custom" as const,
              // No label: the page renders its own headings, and hx-field shows no empty label row.
              label: "",
              keywords: page.labels,
              get template() {
                return content();
              },
            },
          ],
        },
      ];
      return {
        id: page.id,
        group: group.id,
        title: page.title,
        order: index,
        wide: WIDE_SETTINGS_PAGES.has(page.id),
        sections: () => sections,
      };
    }),
  );
}

/** Registers poimen's groups, pages and retired ids; returns a function that removes them again. */
export function registerSettingsPages(
  registry: HxSettingsRegistry,
  content: () => TemplateRef<unknown>,
): () => void {
  const undo = [
    ...POIMEN_SETTINGS_GROUPS.map((group) => registry.registerGroup(group)),
    ...settingsPages(content).map((page) => registry.registerPage(page)),
  ];
  for (const [from, to] of RETIRED_SETTINGS_PAGES) registry.retire(from, to);
  return () => undo.reverse().forEach((remove) => remove());
}
