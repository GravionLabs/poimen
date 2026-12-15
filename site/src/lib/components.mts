/**
 * The pages are plain Markdown and name components as tags (`<Screenshot … />`, `<Video … />`). Markdown cannot
 * render an Astro component, so a tag becomes a placeholder element, and the `MarkdownContent`
 * override renders the component where the placeholder is.
 */
export const COMPONENTS = ["Screenshot", "Video", "Downloads"] as const;
export type ComponentName = (typeof COMPONENTS)[number];

export type Part =
  | { html: string }
  | { component: ComponentName; props: Record<string, string> };

const NAMES = COMPONENTS.join("|");
const TAG = new RegExp(`<(${NAMES})((?:\\s+[\\w-]+="[^"]*")*)\\s*/>`, "g");
const PLACEHOLDER = new RegExp(
  `<div data-component="(${NAMES})" data-props="([^"]*)"></div>`,
  "g",
);

/** Replaces the component tags of a piece of HTML by placeholders; a tag it cannot read throws. */
export function toPlaceholders(html: string): string {
  const out = html.replace(TAG, (_tag, name: string, attributes: string) => {
    const props = Object.fromEntries(
      [...attributes.matchAll(/([\w-]+)="([^"]*)"/g)].map((m) => [m[1], m[2]]),
    );
    const data = encodeURIComponent(JSON.stringify(props));
    return `<div data-component="${name}" data-props="${data}"></div>`;
  });
  const left = new RegExp(`<(${NAMES})\\b`).exec(out);
  if (left) throw new Error(`Cannot read the tag <${left[1]}>: write it as <${left[1]} a="b" />.`);
  return out;
}

/** The rendered HTML of a page, cut at the placeholders. */
export function partsOf(html: string): Part[] {
  const parts: Part[] = [];
  let end = 0;
  for (const found of html.matchAll(PLACEHOLDER)) {
    parts.push({ html: html.slice(end, found.index) });
    parts.push({
      component: found[1] as ComponentName,
      props: JSON.parse(decodeURIComponent(found[2]!)) as Record<string, string>,
    });
    end = found.index + found[0].length;
  }
  parts.push({ html: html.slice(end) });
  return parts;
}
