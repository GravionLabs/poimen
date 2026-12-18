import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { partsOf, toPlaceholders } from "../src/lib/components.mts";
import { APP_TOUR, clipVideoHtml, heroMediaHtml, videoSources } from "../src/lib/videos.mts";

const site = join(import.meta.dirname, "..");
const pages = readdirSync(site, { recursive: true, encoding: "utf8" })
  .map((f) => f.replaceAll("\\", "/"))
  .filter((f) => f.endsWith(".md") && !f.includes("node_modules") && !f.startsWith("public/") && !f.startsWith("dist/"));

const videoTags = (page: string) => readFileSync(join(site, page), "utf8").match(/<Video\b[^>]*>/g) ?? [];

// The videos are rendered in the Pages build and never committed: only the posters must exist.
describe("videos of the pages", () => {
  it("the app tour of the home hero has an alt text and a dark and a light poster that exist", () => {
    expect(APP_TOUR.alt).not.toBe("");
    for (const poster of [APP_TOUR.poster, APP_TOUR.light!]) {
      expect(existsSync(join(site, "public/screenshots", poster)), poster).toBe(true);
    }
    // The hero shows it (src/route-data.ts), the body of the home page no longer.
    expect(videoTags("index.md")).toEqual([]);
  });

  it.each(pages)("%s gives every video a name, an alt text and a dark and a light poster that exist", (page) => {
    for (const tag of videoTags(page)) {
      expect(tag).toMatch(/\bname="[\w-]+"/);
      expect(tag).toMatch(/\balt="[^"]+"/);
      const poster = /\bposter="([^"]+-dark\.png)"/.exec(tag)?.[1];
      const light = /\blight="([^"]+-light\.png)"/.exec(tag)?.[1];
      expect(poster, tag).toBeDefined();
      expect(light, tag).toBeDefined();
      expect(existsSync(join(site, "public/screenshots", poster!)), poster).toBe(true);
      expect(existsSync(join(site, "public/screenshots", light!)), light).toBe(true);
    }
  });

  it("a Video tag becomes a component part with its props", () => {
    const parts = partsOf(toPlaceholders('<p>a</p><Video name="app-tour" poster="p-dark.png" alt="x" />'));
    expect(parts[1]).toEqual({ component: "Video", props: { name: "app-tour", poster: "p-dark.png", alt: "x" } });
  });
});

describe("videoSources", () => {
  let dir: string | undefined;
  afterEach(() => {
    if (dir) rmSync(dir, { recursive: true, force: true });
    dir = undefined;
  });
  const publicDir = (files: string[]) => {
    dir = mkdtempSync(join(tmpdir(), "site-public-"));
    if (files.length > 0) mkdirSync(join(dir, "videos"));
    for (const f of files) writeFileSync(join(dir, "videos", f), "");
    return pathToFileURL(`${dir}/`);
  };

  it("is empty without public/videos (a local build shows the poster)", () => {
    expect(videoSources(publicDir([]), "app-tour")).toEqual([]);
  });

  it("lists the rendered files of the video, webm before mp4", () => {
    expect(videoSources(publicDir(["app-tour.mp4", "app-tour.webm", "other.webm"]), "app-tour")).toEqual([
      { file: "app-tour.webm", type: "video/webm" },
      { file: "app-tour.mp4", type: "video/mp4" },
    ]);
  });

  it("leaves out a format that was not rendered", () => {
    expect(videoSources(publicDir(["app-tour.mp4"]), "app-tour")).toEqual([{ file: "app-tour.mp4", type: "video/mp4" }]);
  });
});

describe("the markup of a video", () => {
  const clip = { name: "tour", alt: 'A "tour" <of> the window', poster: "a-dark.png", light: "a-light.png" };
  let dir: string | undefined;
  afterEach(() => {
    if (dir) rmSync(dir, { recursive: true, force: true });
    dir = undefined;
  });

  it("is a muted, looping video below the base, started by script, with the light poster as data", () => {
    const html = clipVideoHtml("/poimen", [{ file: "tour.webm", type: "video/webm" }], clip);
    expect(html).toBe(
      '<video class="clip-video" muted loop playsinline preload="metadata" aria-label="A &quot;tour&quot; &lt;of&gt; the window"' +
        ' poster="/poimen/screenshots/a-dark.png" data-poster-light="/poimen/screenshots/a-light.png">' +
        '<source src="/poimen/videos/tour.webm" type="video/webm"></video>',
    );
  });

  it("in the hero is the video when it was rendered, else the dark and the light poster", () => {
    dir = mkdtempSync(join(tmpdir(), "site-public-"));
    const publicDir = pathToFileURL(`${dir}/`);
    expect(heroMediaHtml(publicDir, "", clip)).toBe(
      '<img class="light:sl-hidden" src="/screenshots/a-dark.png" alt="A &quot;tour&quot; &lt;of&gt; the window">' +
        '<img class="dark:sl-hidden" src="/screenshots/a-light.png" alt="A &quot;tour&quot; &lt;of&gt; the window">',
    );
    mkdirSync(join(dir, "videos"));
    writeFileSync(join(dir, "videos", "tour.mp4"), "");
    expect(heroMediaHtml(publicDir, "", clip)).toMatch(/^<video class="clip-video"[^>]*><source src="\/videos\/tour\.mp4" type="video\/mp4"><\/video>$/);
  });
});
