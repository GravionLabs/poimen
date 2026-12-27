import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { guideSidebar } from "../guide-sidebar";

const site = join(import.meta.dirname, "..");
const pages = readdirSync(join(site, "guide"), { recursive: true, encoding: "utf8" })
  .map((f) => f.replaceAll("\\", "/"))
  .filter((f) => f.endsWith(".md"));

const links = guideSidebar.flatMap((group) => group.items.map((item) => item.link));

describe("the guide", () => {
  it("has every page in the sidebar, and no other", () => {
    const expected = pages.map(
      (f) => `/guide/${f.replace(/(^|\/)index\.md$/, "$1").replace(/\.md$/, "")}`,
    );
    expect([...links].sort()).toEqual(expected.sort());
  });

  it("lists no page twice", () => {
    expect(new Set(links).size).toBe(links.length);
  });

  it.each(pages)("%s shows a screenshot", (file) => {
    expect(readFileSync(join(site, "guide", file), "utf8")).toContain("<Screenshot ");
  });
});

describe("the exit codes of the console page", () => {
  const usage = /pub const USAGE: &str = r#"([\s\S]*?)"#;/.exec(
    readFileSync(join(site, "..", "src-tauri/crates/poimen-console/src/cli.rs"), "utf8"),
  )![1]!;
  const rows = readFileSync(join(site, "guide/console.md"), "utf8")
    .split("### Exit codes")[1]!
    .split("\n###")[0]!
    .split("\n")
    .filter((line) => /^\| \d+ \|/.test(line))
    .map((line) => line.split("|").slice(1, -1).map((cell) => cell.trim()));

  // The codes of the "Exit: 0 done, 2 usage, .." sentence of one command in `USAGE`.
  const named = (command: string) => {
    const entry = usage.slice(usage.indexOf(`\n  ${command} `) + 1).split(/\n {2}(?! )/)[0]!;
    return [...entry.split("Exit:")[1]!.matchAll(/(?:^|,)\s*(\d+) /g)].map((m) => Number(m[1]));
  };
  const listed = (column: number) =>
    rows.filter((row) => row[column] !== "—").map((row) => Number(row[0]));

  it("lists for `session run` the codes of the help, and 1", () => {
    // 1 comes from `main`, before the session starts: no server.
    expect(listed(1)).toEqual([...named("session run"), 1].sort((a, b) => a - b));
  });

  it("lists for `open` the codes of the help", () => {
    expect(listed(2)).toEqual(named("open"));
  });

  it("lists for `wait` the codes of the help", () => {
    expect(listed(3)).toEqual(named("wait"));
  });

  it("lists for the other commands done, failed and usage", () => {
    expect(listed(4)).toEqual([0, 1, 2]);
  });
});
