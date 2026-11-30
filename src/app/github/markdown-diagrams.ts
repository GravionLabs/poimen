import type { MermaidConfig } from "mermaid";
import { diagramTheme } from "./diagram-theme";
import { sanitizeDiagram } from "./markdown";

/** What of Mermaid is used; a spec passes its own loader. */
export type MermaidLoader = () => Promise<{
  default: Pick<typeof import("mermaid").default, "initialize" | "render">;
}>;

/** Mermaid is a lazy chunk: it is fetched when the first document with a diagram is shown. */
const loadMermaid: MermaidLoader = () => import("mermaid");

/**
 * Keys a diagram (directive or front matter) must not change: the first six are Mermaid's own
 * defaults, the others keep the security level, the colors of the scheme and plain SVG labels
 * (the sanitizer removes `foreignObject`).
 */
const SECURE_KEYS = [
  "secure",
  "securityLevel",
  "startOnLoad",
  "maxTextSize",
  "suppressErrorRendering",
  "maxEdges",
  "theme",
  "themeVariables",
  "themeCSS",
  "fontFamily",
  "altFontFamily",
  "htmlLabels",
  "dompurifyConfig",
];

/** The source of each diagram placeholder and the theme it shows (or is rendering). */
const diagrams = new WeakMap<Element, { source: string; theme: string }>();
let ids = 0;
/** `initialize` is global: renders run one after the other. */
let queue: Promise<void> = Promise.resolve();

/**
 * The post-render step of `renderMarkdown`: every ```` ```mermaid ```` block below `root` becomes a
 * diagram in the colors of the `--term-*` tokens; an invalid one shows the error and its source.
 * Safe to call again: only new blocks, and diagrams whose theme changed, are rendered.
 */
export function renderDiagrams(root: Element, load: MermaidLoader = loadMermaid): Promise<void> {
  for (const code of root.querySelectorAll("pre > code.language-mermaid")) {
    // The source shown below an error is no new block.
    if (code.closest(".mermaid-diagram")) continue;
    const holder = document.createElement("div");
    holder.className = "mermaid-diagram";
    diagrams.set(holder, { source: code.textContent ?? "", theme: "" });
    // The block stays readable until the diagram is there.
    const pre = code.parentElement!;
    pre.replaceWith(holder);
    holder.append(pre);
  }
  const holders = [...root.querySelectorAll(".mermaid-diagram")].filter((h) => diagrams.has(h));
  if (!holders.length) return queue;
  const style = getComputedStyle(document.documentElement);
  const variables = diagramTheme((name) => style.getPropertyValue(name).trim());
  const theme = JSON.stringify(variables);
  for (const holder of holders) {
    const diagram = diagrams.get(holder)!;
    if (diagram.theme === theme) continue;
    diagram.theme = theme;
    queue = queue.then(async () => {
      // Skipped when the document or the theme changed while this waited.
      const stale = () => !holder.isConnected || diagram.theme !== theme;
      if (stale()) return;
      const id = `mermaid-diagram-${++ids}`;
      try {
        const mermaid = (await load()).default;
        const config: MermaidConfig = {
          startOnLoad: false,
          securityLevel: "strict",
          secure: SECURE_KEYS,
          htmlLabels: false,
          suppressErrorRendering: true,
          ...(variables ? { theme: "base", themeVariables: variables } : {}),
        };
        mermaid.initialize(config);
        const { svg } = await mermaid.render(id, diagram.source);
        // `bindFunctions` is never called: no click callback is ever attached.
        if (!stale()) holder.innerHTML = sanitizeDiagram(svg);
      } catch (error) {
        if (!stale()) showError(holder, diagram.source, error);
      }
    });
  }
  return queue;
}

function showError(holder: Element, source: string, error: unknown): void {
  const message = document.createElement("p");
  message.className = "mermaid-error";
  message.setAttribute("role", "alert");
  message.textContent = `Diagram error: ${error instanceof Error ? error.message : String(error)}`;
  const pre = document.createElement("pre");
  const code = document.createElement("code");
  code.textContent = source;
  pre.append(code);
  holder.replaceChildren(message, pre);
}
