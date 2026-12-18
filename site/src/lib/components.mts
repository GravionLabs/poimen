/**
 * The pages are plain Markdown and name components as tags (`<Screenshot … />`, `<Video … />`). Markdown cannot
 * render an Astro component, so a tag becomes a placeholder element, and the `MarkdownContent`
 * override renders the component where the placeholder is.
 *
 * `<Tabs>` and `<TabItem label="…">` (Starlight's) wrap Markdown: each opening and closing tag stands
 * on a line of its own with blank lines around it, so that the Markdown between them is rendered.
 */
export const COMPONENTS = ["Screenshot", "Video", "Downloads"] as const;
export type ComponentName = (typeof COMPONENTS)[number];
export const CONTAINERS = ["Tabs", "TabItem"] as const;
export type ContainerName = (typeof CONTAINERS)[number];

export type Part =
  | { html: string }
  | { component: ComponentName; props: Record<string, string> }
  | { open: ContainerName; props: Record<string, string> }
  | { close: ContainerName };

/** HTML or a component: what a tab item holds. */
export type Leaf = { html: string } | { component: ComponentName; props: Record<string, string> };

/** A part of a page, with a tab group as one node. */
export type Node = Leaf | { tabs: { label: string; parts: Leaf[] }[] };

const NAMES = COMPONENTS.join("|");
const CONTAINER_NAMES = CONTAINERS.join("|");
const ATTRIBUTES = `((?:\\s+[\\w-]+="[^"]*")*)`;
const TAG = new RegExp(`<(${NAMES})${ATTRIBUTES}\\s*/>`, "g");
const OPEN = new RegExp(`<(${CONTAINER_NAMES})${ATTRIBUTES}\\s*>`, "g");
const CLOSE = new RegExp(`</(${CONTAINER_NAMES})>`, "g");
const PLACEHOLDER = new RegExp(
  `<div data-(component|open)="(${NAMES}|${CONTAINER_NAMES})" data-props="([^"]*)"></div>|<div data-close="(${CONTAINER_NAMES})"></div>`,
  "g",
);

const propsOf = (attributes: string) =>
  encodeURIComponent(
    JSON.stringify(
      Object.fromEntries([...attributes.matchAll(/([\w-]+)="([^"]*)"/g)].map((m) => [m[1], m[2]])),
    ),
  );

/** Replaces the component tags of a piece of HTML by placeholders; a tag it cannot read throws. */
export function toPlaceholders(html: string): string {
  const out = html
    .replace(TAG, (_tag, name: string, attributes: string) => {
      return `<div data-component="${name}" data-props="${propsOf(attributes)}"></div>`;
    })
    .replace(OPEN, (_tag, name: string, attributes: string) => {
      return `<div data-open="${name}" data-props="${propsOf(attributes)}"></div>`;
    })
    .replace(CLOSE, (_tag, name: string) => `<div data-close="${name}"></div>`);
  const left = new RegExp(`<(${NAMES}|${CONTAINER_NAMES})\\b`).exec(out);
  if (left) throw new Error(`Cannot read the tag <${left[1]}>: write it as <${left[1]} a="b" />.`);
  return out;
}

/** The rendered HTML of a page, cut at the placeholders. */
export function partsOf(html: string): Part[] {
  const parts: Part[] = [];
  let end = 0;
  for (const found of html.matchAll(PLACEHOLDER)) {
    parts.push({ html: html.slice(end, found.index) });
    if (found[4]) parts.push({ close: found[4] as ContainerName });
    else {
      const props = JSON.parse(decodeURIComponent(found[3]!)) as Record<string, string>;
      if (found[1] === "open") parts.push({ open: found[2] as ContainerName, props });
      else parts.push({ component: found[2] as ComponentName, props });
    }
    end = found.index + found[0].length;
  }
  parts.push({ html: html.slice(end) });
  return parts;
}

/**
 * The parts of a page with each `<Tabs>` … `</Tabs>` as one node of its `<TabItem>`s. Only tab items
 * stand directly in a tab group (white space aside), and tab groups do not nest; anything else throws.
 */
export function nodesOf(parts: Part[]): Node[] {
  const nodes: Node[] = [];
  let tabs: { label: string; parts: Leaf[] }[] | undefined;
  let item: { label: string; parts: Leaf[] } | undefined;
  const fail = (what: string) => {
    throw new Error(`Tabs: ${what}`);
  };
  for (const part of parts) {
    if ("open" in part) {
      if (part.open === "Tabs") {
        if (tabs) fail("a tab group cannot hold another one");
        tabs = [];
      } else {
        if (!tabs || item) fail("<TabItem> stands directly in <Tabs>");
        if (!part.props["label"]) fail("<TabItem> needs a label");
        item = { label: part.props["label"]!, parts: [] };
      }
    } else if ("close" in part) {
      if (part.close === "TabItem") {
        if (!item) fail("</TabItem> without <TabItem>");
        tabs!.push(item!);
        item = undefined;
      } else {
        if (!tabs || item) fail("</Tabs> without <Tabs>, or inside a <TabItem>");
        nodes.push({ tabs: tabs! });
        tabs = undefined;
      }
    } else if (item) item.parts.push(part);
    else if (tabs) {
      if (!("html" in part) || part.html.trim()) fail("only <TabItem>s stand in <Tabs>");
    } else nodes.push(part);
  }
  if (tabs) fail("<Tabs> is not closed");
  return nodes;
}
