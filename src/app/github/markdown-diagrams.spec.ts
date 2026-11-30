// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { renderMarkdown, sanitizeDiagram } from "./markdown";
import { renderDiagrams, type MermaidLoader } from "./markdown-diagrams";

// jsdom lays nothing out; Mermaid measures its labels.
beforeAll(() => {
  const svg = SVGElement.prototype as unknown as Record<string, () => unknown>;
  svg["getBBox"] = () => ({ x: 0, y: 0, width: 60, height: 16 });
  svg["getComputedTextLength"] = () => 60;
});

afterEach(() => {
  document.body.replaceChildren();
  document.documentElement.removeAttribute("style");
});

const load: MermaidLoader = () => import("mermaid");
const block = (source: string) => `\`\`\`mermaid\n${source}\n\`\`\``;

function show(markdown: string): HTMLElement {
  const root = document.createElement("div");
  root.innerHTML = renderMarkdown(markdown);
  document.body.append(root);
  return root;
}

function scheme(bg: string, fg: string): void {
  const style = document.documentElement.style;
  style.setProperty("--term-bg", bg);
  style.setProperty("--term-fg", fg);
}

describe("renderDiagrams", () => {
  it("does not load Mermaid for a document without a mermaid block", async () => {
    const loader = vi.fn(load);
    await renderDiagrams(show("# Title\n\n```ts\nconst a = 1;\n```"), loader);
    expect(loader).not.toHaveBeenCalled();
  });

  it("renders a valid block as a diagram", async () => {
    const root = show(block("sequenceDiagram\n  Alice->>Bob: hello"));
    await renderDiagrams(root, load);
    const svg = root.querySelector(".mermaid-diagram > svg")!;
    expect(svg.textContent).toContain("Alice");
    expect(svg.textContent).toContain("hello");
    expect(root.querySelector("pre")).toBeNull();
  });

  it("shows the error and the source of an invalid block", async () => {
    const root = show(`${block("graph TD\n  A--")}\n\n${block("graph TD\n  Left-->Right")}`);
    await renderDiagrams(root, load);
    const [bad, good] = [...root.querySelectorAll(".mermaid-diagram")];
    expect(bad.querySelector('[role="alert"]')?.textContent).toContain("Parse error");
    expect(bad.querySelector("pre code")?.textContent).toBe("graph TD\n  A--\n");
    expect(bad.querySelector("svg")).toBeNull();
    expect(good.querySelector("svg")?.textContent).toContain("Right");
    // Mermaid leaves nothing behind in the page.
    expect(document.body.children).toHaveLength(1);
  });

  it("shows the error and the source when Mermaid cannot be loaded", async () => {
    const root = show(block("graph TD\n  A-->B"));
    await renderDiagrams(root, () => Promise.reject(new Error("chunk failed")));
    expect(root.querySelector('[role="alert"]')?.textContent).toContain("chunk failed");
    expect(root.querySelector("pre code")?.textContent).toContain("A-->B");
  });

  it("keeps no click callback, link script or markup of a diagram", async () => {
    const root = show(
      block(
        [
          '%%{init: {"securityLevel": "loose", "htmlLabels": true}}%%',
          "graph TD",
          '  A["<img src=x onerror=alert(1)><script>alert(2)</script>go"] --> B[stop]',
          '  click A href "javascript:alert(3)"',
          "  click B call alert(4)",
        ].join("\n"),
      ),
    );
    const alert = vi.fn();
    vi.stubGlobal("alert", alert);
    await renderDiagrams(root, load);
    const diagram = root.querySelector(".mermaid-diagram")!;
    expect(diagram.querySelector("svg")?.textContent).toContain("stop");
    expect(diagram.querySelector("script, img, foreignObject")).toBeNull();
    expect(diagram.innerHTML).not.toMatch(/javascript:|onerror=|onclick=|alert\(4\)/i);
    for (const node of diagram.querySelectorAll("*")) {
      node.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    }
    expect(alert).not.toHaveBeenCalled();
    vi.unstubAllGlobals();
  });

  it("takes the colors from the --term-* tokens and follows a change", async () => {
    scheme("#111214", "#e4e4e0");
    const root = show(
      block('---\nconfig:\n  themeVariables:\n    lineColor: "#ff00ff"\n---\ngraph TD\n  A-->B'),
    );
    await renderDiagrams(root, load);
    const css = () => root.querySelector("svg style")!.textContent!;
    expect(css()).toContain("#e4e4e0");
    expect(css()).not.toContain("#ff00ff");
    const first = root.querySelector("svg")!;
    await renderDiagrams(root, load);
    expect(root.querySelector("svg")).toBe(first);
    scheme("#fbfbf9", "#26272a");
    await renderDiagrams(root, load);
    expect(css()).toContain("#26272a");
    expect(css()).not.toContain("#e4e4e0");
    expect(root.querySelectorAll("svg[id^='mermaid-diagram-']")).toHaveLength(1);
  });
});

describe("sanitizeDiagram", () => {
  it("removes scripts, event handlers, foreignObject and javascript: links", () => {
    const clean = sanitizeDiagram(
      '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">' +
        "<style>.a{fill:#000}</style><script>alert(1)</script>" +
        '<a xlink:href="javascript:alert(2)"><path class="a" d="M0 0L1 1" onclick="alert(3)"/></a>' +
        '<foreignObject><img src="x" onerror="alert(4)"/></foreignObject></svg>',
    );
    expect(clean).not.toMatch(/script|onclick|onerror|foreignObject|alert/i);
    expect(clean).toContain('d="M0 0L1 1"');
    expect(clean).toContain("<style>.a{fill:#000}</style>");
  });
});
