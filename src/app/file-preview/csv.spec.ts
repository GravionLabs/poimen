import { describe, expect, it } from "vitest";
import { parseDelimited, parseTable, tableDelimiter } from "./csv";

describe("tableDelimiter", () => {
  it("is a comma for CSV and a tab for TSV", () => {
    expect(tableDelimiter("/r/a.csv")).toBe(",");
    expect(tableDelimiter("/r/A.TSV")).toBe("\t");
  });

  it.each(["a.txt", "csv", "a.csv.bak", "a.md"])("%s is no table", (path) => {
    expect(tableDelimiter(path)).toBeNull();
  });
});

describe("parseDelimited", () => {
  const csv = (text: string) => parseDelimited(text, ",");

  it("splits records and fields", () => {
    expect(csv("a,b\n1,2\n")).toEqual([
      ["a", "b"],
      ["1", "2"],
    ]);
  });

  it.each([
    ["CRLF", "a\r\nb\r\n"],
    ["CR", "a\rb"],
    ["LF without a last break", "a\nb"],
  ])("ends records at %s", (_, text) => {
    expect(csv(text)).toEqual([["a"], ["b"]]);
  });

  it("keeps delimiters and line breaks of a quoted field", () => {
    expect(csv('"x,y","line 1\r\nline 2",z\nn')).toEqual([["x,y", "line 1\r\nline 2", "z"], ["n"]]);
  });

  it("reads two quotes in a quoted field as one", () => {
    expect(csv('"say ""hi""","""",""\n')).toEqual([['say "hi"', '"', ""]]);
  });

  it("keeps empty fields and empty lines", () => {
    expect(csv(",a,\n\nb,")).toEqual([["", "a", ""], [""], ["b", ""]]);
    expect(csv('a,""')).toEqual([["a", ""]]);
  });

  it("has no record for an empty text and drops a byte order mark", () => {
    expect(csv("")).toEqual([]);
    expect(csv("﻿")).toEqual([]);
    expect(csv('﻿"a",b')).toEqual([["a", "b"]]);
  });

  it("keeps malformed quotes as text", () => {
    expect(csv('5" disk,"a"b,c')).toEqual([['5" disk', "ab", "c"]]);
    expect(csv('a,"open\nb,c')).toEqual([["a", "open\nb,c"]]);
  });

  it("splits TSV at tabs only", () => {
    expect(parseDelimited('a,b\t"c\td"\n', "\t")).toEqual([["a,b", "c\td"]]);
  });

  it("stops after the limit", () => {
    expect(parseDelimited("a\nb\nc", ",", 2)).toEqual([["a"], ["b"]]);
  });
});

describe("parseTable", () => {
  it("takes the first record as the header and evens out the rows", () => {
    expect(parseTable("a,b\n1\n2,3,4", ",")).toEqual({
      header: ["a", "b", ""],
      rows: [
        ["1", "", ""],
        ["2", "3", "4"],
      ],
      widths: [8, 8, 8],
    });
  });

  it("sizes a column by its longest line, between 4 and 40 characters and the padding", () => {
    const table = parseTable(`x,name,note\n1,"short\nlonger line",${"n".repeat(90)}`, ",");
    expect(table).toMatchObject({ widths: [8, 15, 44] });
  });

  it("is null without records", () => {
    expect(parseTable("", ",")).toBeNull();
  });

  it("shows 10 000 data rows and refuses one more", () => {
    const full = "h\n" + "r\n".repeat(10_000);
    const table = parseTable(full, ",");
    expect(table).toHaveProperty("rows.length", 10_000);
    expect(parseTable(full + "r\n", ",")).toBe("too_many_rows");
  });

  it("shows 200 000 cells and refuses more, however few the bytes", () => {
    // One record of 20 fields and 9 999 records filled up to it: 200 000 cells.
    const full = ",".repeat(19) + "\n" + "r\n".repeat(9_999);
    expect(parseTable(full, ",")).toHaveProperty("rows.length", 9_999);
    expect(parseTable("," + full, ",")).toBe("too_many_cells");
    // 30 KB that would be 100 million cells.
    expect(parseTable(",".repeat(9_999) + "\n" + "r\n".repeat(9_999), ",")).toBe("too_many_cells");
  });
});
