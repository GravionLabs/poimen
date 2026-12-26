// The public site: Astro Starlight with the Helix theme. The pages are the Markdown files of this
// folder, read in place (`src/content.config.ts`).
import { existsSync, mkdirSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { unified } from "@astrojs/markdown-remark";
import starlight from "@astrojs/starlight";
import helixStarlight from "@gravionlabs/helix-starlight";
import { remarkGithubAlerts } from "@gravionlabs/helix-starlight/remark";
import { defineConfig } from "astro/config";
import starlightLinksValidator from "starlight-links-validator";
import { guideSidebar } from "./guide-sidebar.ts";
import { remarkSitePages } from "./src/lib/markdown.mts";

// `/<repository>/` on GitHub Pages; the workflow sets SITE_BASE.
const base = process.env["SITE_BASE"] ?? "/";
const prefix = base.replace(/\/$/, "");
const REPO_URL = "https://github.com/GravionLabs/poimen";
// The picture of a shared link (`public/social-preview.png`); crawlers take an absolute address only.
const SOCIAL_IMAGE = `https://gravionlabs.github.io${prefix}/social-preview.png`;

/** A link to a file of `public/` (the examples): no page, so the link check does not know it. */
const isPublicFile = (link) =>
  link.startsWith(`${prefix}/`) &&
  existsSync(fileURLToPath(new URL(`./public${link.slice(prefix.length)}`, import.meta.url)));

/**
 * The home of the guide is written to `guide.html`, but its published address is `/guide/`, so the
 * file is moved there; GitHub Pages redirects `/guide` to it. Listed before Starlight, so that the
 * file is in place when the search index is made.
 */
const guideIndex = {
  name: "poimen-guide-index",
  hooks: {
    "astro:build:done": ({ dir }) => {
      mkdirSync(new URL("guide/", dir), { recursive: true });
      renameSync(new URL("guide.html", dir), new URL("guide/index.html", dir));
    },
  },
};

export default defineConfig({
  base,
  // `guide/spaces.md` is `guide/spaces.html`, served as `/guide/spaces`. Not `format: "file"`: with
  // it Starlight writes `.html` into every link.
  build: { format: "preserve" },
  trailingSlash: "never",
  markdown: {
    // Astro 7 defaults to Sätteri; remark plugins need the unified processor. Starlight's own
    // `:::note` asides do not reach these pages; GitHub alerts (`> [!WARNING]`) are the asides.
    processor: unified({
      remarkPlugins: [remarkGithubAlerts, [remarkSitePages, { base }]],
      smartypants: false,
    }),
  },
  integrations: [
    guideIndex,
    starlight({
      title: "poimen",
      description:
        "A desktop GUI to watch and steer your AI coding agent sessions with editor tabs, menus and a status sidebar.",
      favicon: "/logo.png",
      // Starlight writes `twitter:card` (`summary_large_image`) by itself, but names no picture.
      head: [
        { tag: "meta", attrs: { property: "og:image", content: SOCIAL_IMAGE } },
        { tag: "meta", attrs: { name: "twitter:image", content: SOCIAL_IMAGE } },
      ],
      social: [{ icon: "github", label: "GitHub", href: REPO_URL }],
      editLink: { baseUrl: `${REPO_URL}/edit/main/site/` },
      sidebar: guideSidebar,
      tableOfContents: { minHeadingLevel: 2, maxHeadingLevel: 3 },
      // Renders the Astro components that the plain Markdown pages name.
      components: { MarkdownContent: "./src/components/MarkdownContent.astro" },
      plugins: [
        helixStarlight({
          // The amber of the app icon; a darker step on light ground for contrast.
          brand: { light: "#b45309", dark: "#e9a93f" },
          logo: "./public/logo.png",
          nav: [
            { text: "Guide", link: "/guide" },
            { text: "Download", link: "/download" },
            { text: "Changelog", link: `${REPO_URL}/blob/main/CHANGELOG.md` },
            { text: "GitHub", link: REPO_URL },
          ],
          footer: "Released under the MIT or Apache-2.0 license.",
        }),
        // A link that leads nowhere fails the build. Not checked: the home page keeps its trailing
        // slash, which the check forbids with `trailingSlash: "never"`.
        starlightLinksValidator({
          exclude: ({ link }) => link === `${prefix}/` || isPublicFile(link),
          errorOnLocalLinks: false,
        }),
      ],
    }),
  ],
});
