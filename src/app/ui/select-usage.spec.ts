import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * An `hx-select` sits in an `hx-field`, is `size="small"` and has an accessible name (#1361,
 * `docs/agents/frontend/forms-and-rows.md`), and no component styles a `select`. A native `<select>` is held by
 * `helix/no-raw-control` and, in TypeScript, by the `native-select` ratchet.
 */
function sources(dir: string, pattern: RegExp): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path, pattern);
    return pattern.test(name) && !name.endsWith(".spec.ts") ? [path] : [];
  });
}

const templates = sources("src/app", /\.(html|ts)$/).map(
  (file) => [file, readFileSync(file, "utf8")] as const,
);

describe("selects", () => {
  it("sit in an hx-field, are small and have an accessible name", () => {
    const bad = templates.flatMap(([file, text]) => {
      // The `<hx-select>` elements outside every `<hx-field>`.
      const outside = text.replace(/<hx-field[\s>].*?<\/hx-field>/gs, "");
      const loose = (outside.match(/<hx-select[\s>]/g) ?? []).map(() => `${file}: no hx-field`);
      const tags = text.match(/<hx-select\s(?:[^>"']|"[^"]*"|'[^']*')*>/g) ?? [];
      return [
        ...loose,
        ...tags.flatMap((tag) => [
          ...(tag.includes('size="small"') ? [] : [`${file}: not size="small"`]),
          ...(/\[?ariaLabel(ledby)?\]?=/.test(tag) ? [] : [`${file}: no accessible name`]),
        ]),
      ];
    });
    expect(bad).toEqual([]);
  });

  it("are not styled by a component", () => {
    // A type selector `select` in a stylesheet or in inline `styles`.
    const rule = /(^|[\s,>+~}(])select(?=[\s]*[,{]|:[a-z-]+[^;]*\{)/m;
    const styled = [
      ...sources("src/app", /\.css$/).map((f) => [f, readFileSync(f, "utf8")] as const),
      ["src/styles.css", readFileSync("src/styles.css", "utf8")] as const,
      ...templates.flatMap(([file, text]) => {
        const styles = /styles: `([^`]*)`/.exec(text);
        return styles ? [[file, styles[1]] as const] : [];
      }),
    ]
      .filter(([, css]) => rule.test(css.replace(/\/\*.*?\*\//gs, "")))
      .map(([file]) => file);
    expect(styled).toEqual([]);
  });
});
