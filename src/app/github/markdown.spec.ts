// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderMarkdown } from "./markdown";

describe("renderMarkdown", () => {
  it("renders Markdown", () => {
    const html = renderMarkdown("# Title\n\nSome **bold** and `code`\n\n- a\n- b");
    expect(html).toContain("<h1>Title</h1>");
    expect(html).toContain("<strong>bold</strong>");
    expect(html).toContain("<code>code</code>");
    expect(html).toContain("<li>a</li>");
  });

  it("strips script tags", () => {
    const html = renderMarkdown("hi <script>alert(1)</script> there");
    expect(html).not.toContain("<script");
    expect(html).not.toContain("alert(1)");
    expect(html).toContain("hi");
  });

  it("strips event handlers", () => {
    const html = renderMarkdown(
      '<img src="x" onerror="alert(1)"> <a href="https://a.b" onclick="x()">l</a>',
    );
    expect(html).not.toMatch(/onerror|onclick/i);
    expect(html).toContain('href="https://a.b"');
  });

  it("strips javascript: and data: URLs from links and images", () => {
    const html = renderMarkdown(
      '[x](javascript:alert(1)) <a href="JaVaScRiPt:alert(2)">y</a> ![i](data:text/html;base64,AAAA)',
    );
    expect(html).not.toMatch(/javascript:/i);
    expect(html).not.toMatch(/data:/i);
  });

  it("drops image maps, whose areas are links no click handler sees", () => {
    const html = renderMarkdown(
      '<img src="./a.png" usemap="#m" ismap><map name="m"><area shape="default" href="https://example.com/"></map>',
    );
    expect(html).toContain("<img");
    expect(html).not.toMatch(/<map|<area|usemap|ismap|example\.com/i);
  });

  const parse = (source: string): HTMLElement => {
    const root = document.createElement("template");
    root.innerHTML = renderMarkdown(source);
    return root.content as unknown as HTMLElement;
  };
  const links = (root: HTMLElement) =>
    [...root.querySelectorAll("a")].map((a) => [a.getAttribute("href"), a.textContent]);

  it("shows a remote image as its alt text and a link instead of loading it", () => {
    const root = parse("![a pixel](https://example.com/a.png?d=secret)");

    expect(root.querySelector("img")).toBeNull();
    expect(root.querySelector(".remote-image")?.textContent).toBe(
      "Remote image “a pixel”: https://example.com/a.png?d=secret",
    );
    expect(links(root)).toEqual([
      ["https://example.com/a.png?d=secret", "https://example.com/a.png?d=secret"],
    ]);
  });

  it.each([
    "![x](http://example.com/a.png)",
    "![x](//example.com/a.png)",
    '<img src="/\\example.com/a.png">',
    '<img src=" https://example.com/a.png">',
    '<picture><source srcset="https://example.com/a.png"><img src="/a.png"></picture>',
    '<img src="/a.png" srcset="https://example.com/a.png 2x">',
    '<video src="https://example.com/a.mp4" poster="https://example.com/a.png"></video>',
    '<audio><source src="https://example.com/a.mp3"></audio>',
    '<table background="https://example.com/a.png"><tr><td>x</td></tr></table>',
    '<div style="background:url(https://example.com/a.png)">x</div>',
  ])("leaves nothing that loads a remote URL in %s", (source) => {
    const root = parse(source);
    const loading = [...root.querySelectorAll("*")].flatMap((el) =>
      [...el.attributes].filter(
        (at) =>
          ["src", "srcset", "poster", "background", "style"].includes(at.name) &&
          /example\.com/.test(at.value),
      ),
    );

    expect(loading).toEqual([]);
  });

  it("puts the link to a linked remote image after the link around it", () => {
    const root = parse("[![build](https://example.com/badge.svg)](https://example.com/ci)");

    expect(root.querySelector("img")).toBeNull();
    expect(links(root)).toEqual([
      ["https://example.com/ci", "build"],
      ["https://example.com/badge.svg", "https://example.com/badge.svg"],
    ]);
  });

  it("keeps relative images and anchor links", () => {
    const root = parse("![a](./a.png) ![b](/b.png) [top](#top)");

    expect([...root.querySelectorAll("img")].map((i) => i.getAttribute("src"))).toEqual([
      "./a.png",
      "/b.png",
    ]);
    expect(links(root)).toEqual([["#top", "top"]]);
  });

  it("keeps https links and tolerates empty input", () => {
    expect(renderMarkdown("[ok](https://github.com/o/n)")).toContain(
      'href="https://github.com/o/n"',
    );
    expect(renderMarkdown("")).toBe("");
  });

  it("returns the empty string when a frameset leaves the sanitizer no body to return", () => {
    const source = '<frameset onload="alert(1)"><frame src="javascript:alert(2)"></frameset>';

    expect(renderMarkdown(source)).toBe("");
  });
});
