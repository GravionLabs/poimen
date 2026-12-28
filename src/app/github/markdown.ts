import DOMPurify from "dompurify";
import { Marked } from "marked";

const marked = new Marked({ gfm: true, breaks: false });

/** Only these URL schemes survive in links and images; `javascript:` and `data:` do not. */
const SAFE_URI = /^(?:https?:|mailto:|#|\/|\.)/i;

// DOMPurify lets `data:` through on images whatever the URI pattern says; bodies get none.
DOMPurify.addHook("afterSanitizeAttributes", (node) => {
  if (node.getAttribute?.("src")?.trim().toLowerCase().startsWith("data:")) {
    node.removeAttribute("src");
  }
});

/** A host no body can name: what resolves to another one leaves the app. */
const APP_BASE = new URL("https://app.invalid/");

/** The absolute URL of an image source that leaves the app, `null` for a relative one. */
function remoteUrl(src: string): string | null {
  let url: URL;
  try {
    url = new URL(src, APP_BASE);
  } catch {
    return src;
  }
  return url.origin !== APP_BASE.origin || /^\s*https?:/i.test(src) ? url.href : null;
}

/**
 * Replaces every remote image below `root` with its alt text and a link: a view must not send a
 * request on its own, since the URL can carry data out (#2305). Inside a link the alt text stays
 * there and the image link follows, because links do not nest.
 */
function linkRemoteImages(root: Element): void {
  const page = root.ownerDocument;
  // Backwards, so that the links after one shared anchor keep their order.
  for (const image of [...root.querySelectorAll("img")].reverse()) {
    const url = remoteUrl(image.getAttribute("src") ?? "");
    if (url === null) continue;
    const alt = image.getAttribute("alt")?.trim() ?? "";
    const link = page.createElement("a");
    link.setAttribute("href", url);
    link.textContent = url;
    const placeholder = page.createElement("span");
    placeholder.className = "remote-image";
    const around = image.closest("a");
    if (around) {
      placeholder.append("Remote image: ", link);
      image.replaceWith(alt || "image");
      around.after(" ", placeholder);
    } else {
      placeholder.append(alt ? `Remote image “${alt}”: ` : "Remote image: ", link);
      image.replaceWith(placeholder);
    }
  }
}

/**
 * The URL of a link of a remote image's placeholder, `null` for any other link. The user clicks it
 * to see the image in the system browser, whatever host it is on.
 */
export function remoteImageHref(link: Element): string | null {
  const href = link.getAttribute("href") ?? "";
  return link.closest(".remote-image") && /^https?:/i.test(href) ? href : null;
}

/**
 * Issue and pull request bodies are untrusted: they are rendered as Markdown and always
 * sanitized (no script, no event handlers, no `javascript:` URLs, nothing that loads a remote
 * URL). The only place that turns Markdown into HTML.
 */
export function renderMarkdown(source: string): string {
  const html = marked.parse(source ?? "", { async: false });
  // A DOM of an inert document: its images do not load while they are replaced.
  const body = DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: [
      "style",
      "form",
      "input",
      "button",
      "iframe",
      "object",
      "embed",
      "video",
      "audio",
      "source",
      "track",
      // An `area` is a link outside the click handlers of the views, which look for `a`.
      "map",
      "area",
    ],
    FORBID_ATTR: ["style", "srcset", "poster", "background", "usemap", "ismap"],
    ALLOWED_URI_REGEXP: SAFE_URI,
    RETURN_DOM: true,
  });
  // No element, e.g. for a `<frameset>`, whose document has no body: nothing sanitized to show.
  if (!body) return "";
  linkRemoteImages(body);
  return body.innerHTML;
}

/**
 * A diagram's SVG (`markdown-diagrams.ts`) is as untrusted as the block it came from: only SVG
 * survives, without scripts, event handlers, `foreignObject` or `javascript:` URLs. `style` stays,
 * it holds the diagram's theme. The URL pattern is DOMPurify's own: `SAFE_URI` would also drop
 * geometry attributes such as `d`.
 */
export function sanitizeDiagram(svg: string): string {
  return DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true, svgFilters: true } });
}
