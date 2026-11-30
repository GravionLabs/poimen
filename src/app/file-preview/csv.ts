/** Data rows (without the header row) a table shows at most; a larger file is source only. */
export const MAX_TABLE_ROWS = 10_000;

/** Column widths in `ch`, from the longest line of the column's cells. */
const MIN_COLUMN_CH = 4;
const MAX_COLUMN_CH = 40;
/** Room for the padding of a cell. */
const CELL_PADDING_CH = 4;

export type Delimiter = "," | "\t";

/** The delimiter of a file shown as a table, `null` for any other file. */
export function tableDelimiter(path: string): Delimiter | null {
  if (/\.csv$/i.test(path)) return ",";
  if (/\.tsv$/i.test(path)) return "\t";
  return null;
}

/**
 * The records of RFC 4180 text: a quoted field may hold delimiters, line breaks and `""` for one
 * quote; records end with CRLF, LF or CR, and the last line break adds no record. A byte order mark
 * is dropped. Malformed text is kept rather than refused: a quote inside an unquoted field and text
 * after a closing quote are literal, and a quoted field without an end runs to the end of the text.
 * Stops after `limit` records.
 */
export function parseDelimited(text: string, delimiter: Delimiter, limit = Infinity): string[][] {
  const records: string[][] = [];
  let record: string[] = [];
  let at = text.startsWith("﻿") ? 1 : 0;
  while (at < text.length && records.length < limit) {
    let field = "";
    if (text[at] === '"') {
      at++;
      for (;;) {
        const quote = text.indexOf('"', at);
        if (quote < 0) {
          field += text.slice(at);
          at = text.length;
          break;
        }
        field += text.slice(at, quote);
        at = quote + 1;
        if (text[at] !== '"') break;
        field += '"';
        at++;
      }
    }
    let end = at;
    while (end < text.length && ![delimiter, "\r", "\n"].includes(text[end])) end++;
    record.push(field + text.slice(at, end));
    at = end;
    if (text[at] === delimiter) {
      at++;
      // A delimiter at the very end is followed by one empty field.
      if (at === text.length) record.push("");
      else continue;
    } else if (text[at] === "\r" && text[at + 1] === "\n") {
      at += 2;
    } else {
      at++;
    }
    records.push(record);
    record = [];
  }
  return records;
}

export interface Table {
  /** The first record. */
  header: string[];
  /** The other records, each as long as the header. */
  rows: string[][];
  /** The width of each column in `ch`. */
  widths: number[];
}

/**
 * The table of a delimited text, its first record as the header row. Short records are filled with
 * empty cells, and a longer one widens the table. `"too_large"` over `MAX_TABLE_ROWS` data rows,
 * `null` for a text without records.
 */
export function parseTable(text: string, delimiter: Delimiter): Table | "too_large" | null {
  // The header, the allowed rows and one more to see that there are too many.
  const records = parseDelimited(text, delimiter, MAX_TABLE_ROWS + 2);
  if (records.length === 0) return null;
  if (records.length > MAX_TABLE_ROWS + 1) return "too_large";
  const columns = records.reduce((most, record) => Math.max(most, record.length), 0);
  for (const record of records) while (record.length < columns) record.push("");
  const widths = Array.from({ length: columns }, () => MIN_COLUMN_CH);
  for (const record of records) {
    record.forEach((cell, column) => {
      if (widths[column] === MAX_COLUMN_CH) return;
      for (const line of cell.split(/\r\n|\r|\n/)) {
        widths[column] = Math.min(MAX_COLUMN_CH, Math.max(widths[column], line.length));
      }
    });
  }
  const [header, ...rows] = records;
  return { header, rows, widths: widths.map((width) => width + CELL_PADDING_CH) };
}
