import { posix, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { visit } from "unist-util-visit";
import { toPlaceholders } from "./components.mts";
import { routeOf } from "./pages.mts";

const siteRoot = fileURLToPath(new URL("../..", import.meta.url));

/** Another site, another protocol or a heading of the same page. */
const EXTERNAL = /^([a-z][a-z0-9+.-]*:|\/\/|#)/i;

/**
 * The address of a link of a page on the built site: root and relative links get the `base`, and no
 * trailing slash but on the home page, as Starlight writes its own links. `page` is the file,
 * relative to the site folder.
 */
export function siteLink(href: string, page: string, base: string): string {
  if (EXTERNAL.test(href)) return href;
  const [target = "", ...rest] = href.split(/(?=[?#])/);
  const path = posix.resolve("/", posix.dirname(page), target).replace(/(?<=.)\/$/, "");
  return `${base.replace(/\/$/, "")}${path}${rest.join("")}`;
}

/** The anchor VitePress gave a heading: runs of spaces and punctuation are one `-`. */
export function headingId(text: string): string {
  return text
    .replace(/[\s~`!@#$%^&*()\-_+=[\]{}|\\;:"'<>,.?/]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .toLowerCase();
}

const textOf = (node: MarkdownNode): string =>
  node.value ?? (node.children ?? []).map(textOf).join("");

/** The parts of the Markdown tree (mdast) that the plugin reads and changes. */
export interface MarkdownNode {
  type: string;
  depth?: number;
  url?: string;
  value?: string;
  children?: MarkdownNode[];
  data?: { hProperties?: Record<string, string> };
}

/** The parts of the file (vfile) that the plugin reads and changes. */
export interface MarkdownFile {
  path?: string;
  data?: { astro?: { frontmatter?: Record<string, unknown> } };
}

/**
 * What starlight-links-validator reads from the front matter of a rendered page (the page itself is
 * made from the data of the content collection, which this does not change): `slug`, because it
 * takes the address of a page from its place below `src/content/docs` and these pages are elsewhere,
 * and the hero links with `base`, which the hero adds only when it renders.
 */
function prepareForLinkCheck(frontmatter: Record<string, unknown>, page: string, base: string) {
  frontmatter["slug"] = routeOf(page).slice(1).replace(/\/$/, "") || "/";
  const hero = frontmatter["hero"] as { actions?: { link: string }[] } | undefined;
  if (!hero?.actions) return;
  const actions = hero.actions.map((a) => ({ ...a, link: siteLink(a.link, page, base) }));
  frontmatter["hero"] = { ...hero, actions };
}

/**
 * The remark plugin of the site: links get their address on the site, component tags become
 * placeholders, and the first `# ` heading is dropped, because Starlight renders the title.
 */
export function remarkSitePages({ base }: { base: string }) {
  return (tree: MarkdownNode, file: MarkdownFile) => {
    if (!file.path) return;
    const page = relative(siteRoot, file.path).replaceAll("\\", "/");
    if (page.startsWith("../")) return;
    const frontmatter = file.data?.astro?.frontmatter;
    if (frontmatter) prepareForLinkCheck(frontmatter, page, base);
    const children = tree.children ?? [];
    const title = children.findIndex((node) => node.type === "heading" && node.depth === 1);
    if (title !== -1) children.splice(title, 1);
    visit(tree, (node: MarkdownNode) => {
      // Astro's slugger writes `--option` as `---option`; keep the published anchor.
      if (node.type === "heading" && textOf(node).includes("--")) {
        node.data = { ...node.data, hProperties: { id: headingId(textOf(node)) } };
      }
      // `definition` is the target of a reference link (`[text][name]`).
      if ((node.type === "link" || node.type === "definition") && node.url) {
        node.url = siteLink(node.url, page, base);
      }
      // A link written as HTML (the downloads of the examples) needs the `base` as well.
      if (node.type === "html" && node.value) {
        node.value = toPlaceholders(node.value).replace(
          /(<a\s[^>]*?\bhref=")(\/[^"]*)/g,
          (_match, start: string, href: string) => `${start}${siteLink(href, page, base)}`,
        );
      }
    });
  };
}
