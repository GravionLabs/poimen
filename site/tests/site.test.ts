import { execFile } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { promisify } from "node:util";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { nodesOf, partsOf, toPlaceholders } from "../src/lib/components.mts";
import { headingId, siteLink } from "../src/lib/markdown.mts";
import { pageId, routeOf, titleOf } from "../src/lib/pages.mts";

const site = resolve(import.meta.dirname, "..");
const astro = join(
  dirname(createRequire(import.meta.url).resolve("astro/package.json")),
  "bin/astro.mjs",
);

/** The pages of the public site: links from outside lead to them, so none may move or vanish. */
const BUILT = [
  "404.html",
  "download.html",
  "guide/accounts-and-limits.html",
  "guide/agent-board.html",
  "guide/agentic-workflows.html",
  "guide/agents.html",
  "guide/board.html",
  "guide/changes.html",
  "guide/compare.html",
  "guide/console.html",
  "guide/faq.html",
  "guide/files.html",
  "guide/getting-started.html",
  "guide/github.html",
  "guide/index.html",
  "guide/installation.html",
  "guide/mcp.html",
  "guide/multi-repo.html",
  "guide/objective-runs.html",
  "guide/organization-build.html",
  "guide/project-file.html",
  "guide/remote-machines.html",
  "guide/runs.html",
  "guide/sandbox.html",
  "guide/scripts.html",
  "guide/settings.html",
  "guide/shortcuts.html",
  "guide/spaces.html",
  "guide/terminals.html",
  "index.html",
  "public/examples/scripts/cleanup-merged-branches.html",
];

describe("pages", () => {
  it("keeps the addresses of VitePress with clean URLs", () => {
    expect(pageId("guide/spaces.md")).toBe("guide/spaces");
    expect(routeOf("guide/index.md")).toBe("/guide/");
    expect(routeOf("index.md")).toBe("/");
    expect(routeOf("download.md")).toBe("/download");
  });

  it("takes the title from the first heading", () => {
    expect(titleOf("# The `poimen` window\n\n## Not this")).toBe("The poimen window");
    expect(titleOf("## Only a section")).toBeUndefined();
  });

  it("puts root and relative links below the base", () => {
    expect(siteLink("/guide/", "index.md", "/poimen/")).toBe("/poimen/guide");
    expect(siteLink("./spaces#layouts", "guide/index.md", "/poimen/")).toBe(
      "/poimen/guide/spaces#layouts",
    );
    expect(siteLink("#keys", "guide/faq.md", "/poimen/")).toBe("#keys");
    expect(siteLink("https://example.org/x/", "index.md", "/poimen/")).toBe(
      "https://example.org/x/",
    );
  });

  it("keeps one dash for the dashes of an option in a heading", () => {
    expect(headingId("Remote machines: --machine and poimen machines")).toBe(
      "remote-machines-machine-and-poimen-machines",
    );
  });
});

describe("component tags", () => {
  it("become placeholders that carry their attributes", () => {
    const html = toPlaceholders('<p>a</p><Screenshot src="a.png" alt="1 > 0, \'x\'" /><p>b</p>');
    expect(partsOf(html)).toEqual([
      { html: "<p>a</p>" },
      { component: "Screenshot", props: { src: "a.png", alt: "1 > 0, 'x'" } },
      { html: "<p>b</p>" },
    ]);
  });

  it("fail when a tag cannot be read", () => {
    expect(() => toPlaceholders('<Screenshot src="a.png">')).toThrow(/Screenshot/);
  });

  it("group the Markdown between <Tabs> and <TabItem> into one tab group", () => {
    const html = toPlaceholders(
      '<p>a</p><Tabs>\n<TabItem label="One">\n<p>1</p><Screenshot src="1.png" /></TabItem>\n' +
        '<TabItem label="Two"><p>2</p></TabItem></Tabs><p>b</p>',
    );
    expect(nodesOf(partsOf(html))).toEqual([
      { html: "<p>a</p>" },
      {
        tabs: [
          {
            label: "One",
            parts: [{ html: "\n<p>1</p>" }, { component: "Screenshot", props: { src: "1.png" } }, { html: "" }],
          },
          { label: "Two", parts: [{ html: "<p>2</p>" }] },
        ],
      },
      { html: "<p>b</p>" },
    ]);
  });

  it("fail on a tab group that is not closed or holds more than tab items", () => {
    const nodes = (html: string) => nodesOf(partsOf(toPlaceholders(html)));
    expect(() => nodes('<Tabs><TabItem label="One"></TabItem>')).toThrow(/not closed/);
    expect(() => nodes("<Tabs><p>x</p></Tabs>")).toThrow(/only <TabItem>s/);
    expect(() => nodes("<Tabs><TabItem></TabItem></Tabs>")).toThrow(/label/);
  });
});

describe("the built site", () => {
  const base = "/poimen/";
  let out = "";
  const read = (file: string) => readFileSync(join(out, file), "utf8");

  beforeAll(async () => {
    out = mkdtempSync(join(tmpdir(), "site-"));
    // Vitest sets Vite's variables for its own run; the build must not inherit them.
    const env = { ...process.env, SITE_BASE: base, NODE_ENV: "production" };
    for (const name of ["BASE_URL", "MODE", "DEV", "PROD", "SSR", "TEST", "VITEST"]) {
      delete (env as Record<string, string | undefined>)[name];
    }
    await promisify(execFile)(process.execPath, [astro, "build", "--outDir", out], {
      cwd: site,
      env,
    });
  }, 180_000);

  afterAll(() => rmSync(out, { recursive: true, force: true }));

  it("has every page at its path, and the files of public/", () => {
    const built = readdirSync(out, { recursive: true, encoding: "utf8" })
      .map((f) => f.replaceAll("\\", "/"))
      .filter((f) => f.endsWith(".html") && !/^(pagefind|examples)\//.test(f))
      .sort();
    expect(built).toEqual(BUILT);
    for (const file of [
      "logo.png",
      "examples/git-cleanup-merged",
      "examples/scripts/cleanup-merged-branches.md",
      "examples/setup-deliver-app.sh",
      "pagefind/pagefind.js",
    ]) {
      expect(existsSync(join(out, file)), file).toBe(true);
    }
  });

  it("links to pages without `.html`, under the base, with sidebar, nav and edit link", () => {
    const page = read("guide/spaces.html");
    expect(page).toContain(`href="${base}guide/terminals"`);
    expect(page).toContain(`href="${base}download"`);
    expect(page).not.toMatch(/href="\/poimen\/[^"]*\.html/);
    expect(page).toContain("https://github.com/GravionLabs/poimen/edit/main/site/guide/spaces.md");
  });

  it("puts the links written as HTML below the base", () => {
    expect(read("guide/scripts.html")).toContain(`href="${base}examples/git-cleanup-merged"`);
  });

  it("keeps the anchor of a heading with an option", () => {
    expect(read("guide/console.html")).toContain(
      'id="remote-machines-machine-and-poimen-machines"',
    );
  });

  it("shows the hero and the six feature cards, each leading to a page", () => {
    const home = read("index.html");
    expect(home).toContain("One window for all your AI coding agents");
    const links = [...home.matchAll(/<a class="VPFeature" href="\/poimen\/([^"#]+)"/g)];
    expect(links).toHaveLength(6);
    for (const [, link] of links) expect(BUILT).toContain(`${link}.html`);
  });

  it("plays the app tour in the hero, and no longer in the body", () => {
    const home = read("index.html");
    const hero = /<div class="VPHero[^"]*has-media[^"]*"[\s\S]*?<div class="media"[^>]*>([\s\S]*?)<\/div>/.exec(home)?.[1];
    expect(hero, "the hero has wide media").toBeDefined();
    const shot = (file: string) => `${base}screenshots/${file}`;
    if (hero!.includes("<video")) {
      // The Pages build rendered the videos: one video with both posters and the base-prefixed sources.
      expect(hero).toMatch(/<video class="clip-video" muted loop playsinline[^>]*aria-label="The poimen window/);
      expect(hero).toContain(`poster="${shot("sidebar-dark.png")}"`);
      expect(hero).toContain(`data-poster-light="${shot("sidebar-light.png")}"`);
      expect(hero).toMatch(new RegExp(`<source src="${base}videos/app-tour\\.(webm|mp4)"`));
      expect(hero).not.toMatch(/\bautoplay\b/);
    } else {
      // A local build without videos: the dark and the light poster, each hidden in the other theme.
      expect(hero).toContain(`<img class="light:sl-hidden" src="${shot("sidebar-dark.png")}" alt="The poimen window`);
      expect(hero).toContain(`<img class="dark:sl-hidden" src="${shot("sidebar-light.png")}" alt="The poimen window`);
    }
    const body = home.slice(home.indexOf('id="what-is-poimen"'));
    expect(body).not.toMatch(/sidebar-(dark|light)\.png|app-tour|<video/);
    // The script that starts the hero video is on the page.
    expect(home).toMatch(/<script type="module">[^<]*prefers-reduced-motion[^<]*video\.clip-video/);
  });

  it("shows a look around as one tab group of six tabs with one screenshot each", () => {
    const home = read("index.html");
    const groups = home.split("<starlight-tabs").slice(1);
    expect(groups).toHaveLength(1);
    const group = groups[0]!.split("</starlight-tabs>")[0]!;
    const labels = [...group.matchAll(/role="tab"[^>]*>([^<]*)</g)].map((m) => m[1]!.trim());
    expect(labels).toEqual(["Spaces", "Agent status", "Files", "Flow", "Review", "Board"]);
    const panels = group.split('role="tabpanel"').slice(1);
    expect(panels).toHaveLength(6);
    for (const panel of panels) {
      expect(panel.match(/<figure class="shot/g)).toHaveLength(1);
      expect(panel).toMatch(/class="shot-light"/);
      expect(panel).toMatch(new RegExp(`href="${base}guide/`));
    }
  });

  it("orders the home page: what it is, a look around, download, learn more", () => {
    const home = read("index.html");
    const at = (text: string) => {
      const index = home.indexOf(text);
      expect(index, text).toBeGreaterThan(-1);
      return index;
    };
    const order = [
      at('class="VPFeature"'),
      at('id="what-is-poimen"'),
      at('id="a-look-around"'),
      at("<starlight-tabs"),
      at('id="download"'),
      at('href="/poimen/download#code-signing-policy"'),
      at('id="learn-more"'),
    ];
    expect(order).toEqual([...order].sort((a, b) => a - b));
  });

  it("renders the components of the pages", () => {
    expect(read("download.html")).toContain('data-platform="windows"');
    expect(read("download.html")).toContain('id="code-signing-policy"');
    expect(read("guide/organization-build.html")).toMatch(/starlight-aside--caution[\s\S]{0,400}Experimental[\s\S]{0,400}has not yet run/);
    expect(read("guide/index.html")).toMatch(/organization-build"[^<]*>[\s\S]{0,300}Experimental/);
    expect(read("index.html")).toContain(`href="${base}download#code-signing-policy">Code signing policy</a>`);
    for (const file of BUILT) expect(read(file)).not.toMatch(/<(Screenshot|Downloads|Tabs|TabItem)\b|data-props|data-close="/);
  });
});
