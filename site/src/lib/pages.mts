/** Which Markdown files of the site folder are pages, and at which address each one is. */
// The example script of `public/` is a page too: VitePress rendered it, so its address is published.
export const PAGE_PATTERN = ["index.md", "download.md", "compare.md", "guide/**/*.md", "public/examples/**/*.md"];

/** The id of the page of a file: `guide/spaces.md` gives `guide/spaces`. */
export function pageId(entry: string): string {
  return entry.replace(/\.md$/, "");
}

/** The path of the page of a file below the `base`: `/`, `/download`, `/guide/`. */
export function routeOf(entry: string): string {
  return `/${pageId(entry).replace(/(^|\/)index$/, "$1")}`;
}

/** The title of a page without one in its front matter: its first `# ` heading. */
export function titleOf(markdown: string): string | undefined {
  return /^#\s+(.+?)\s*$/m.exec(markdown)?.[1]?.replaceAll("`", "");
}
