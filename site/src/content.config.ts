// The pages stay where they are (this folder, outside `src/content/docs`): a content collection with
// a `glob` loader reads them in place.
import { readFileSync } from "node:fs";
import { docsSchema } from "@astrojs/starlight/schema";
import { helixSchema } from "@gravionlabs/helix-starlight/schema";
import { glob, type Loader } from "astro/loaders";
import { defineCollection } from "astro:content";
import { PAGE_PATTERN, pageId, titleOf } from "./lib/pages.mts";

const pages = glob({
  base: ".",
  pattern: PAGE_PATTERN,
  generateId: ({ entry }) => pageId(entry),
});

/** The glob loader, with the title taken from the first heading of a page without front matter. */
const docs: Loader = {
  name: "poimen-docs",
  load: (context) =>
    pages.load({
      ...context,
      parseData: (props) =>
        context.parseData({
          ...props,
          data: {
            ...props.data,
            // The example script has no heading, but a `name`.
            title:
              props.data["title"] ??
              titleOf(readFileSync(props.filePath!, "utf8")) ??
              props.data["name"],
          },
        }),
    }),
};

export const collections = {
  docs: defineCollection({ loader: docs, schema: docsSchema({ extend: helixSchema }) }),
};
