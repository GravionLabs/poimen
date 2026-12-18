// Starlight route middleware: the home page gets the app tour as wide media in its hero
// (`hero.image.html`, rendered by the Helix theme's Hero). The script that starts it is the page's
// own (`MarkdownContent.astro`).
import { defineRouteMiddleware } from "@astrojs/starlight/route-data";
import { publicDir } from "astro:config/server";
import { APP_TOUR, heroMediaHtml } from "./lib/videos.mts";

export const onRequest = defineRouteMiddleware((context) => {
  const { entry } = context.locals.starlightRoute;
  // The file, not the id: Starlight gives the home page the id "".
  if (entry.filePath !== "index.md") return;
  const prefix = import.meta.env.BASE_URL.replace(/\/$/, "");
  entry.data.hero = {
    ...entry.data.hero,
    image: { html: heroMediaHtml(publicDir, prefix, APP_TOUR) },
  } as typeof entry.data.hero;
});
