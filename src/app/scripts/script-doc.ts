import { isMap, isScalar, isSeq, parseDocument, Scalar, type Document } from "yaml";

/**
 * The form side of a script's text (ADR 0019): reads the frontmatter keys into form values and
 * writes one value back into the text, keeping comments, unknown keys and the prompt. The text is
 * the only state, so the form and the raw view cannot differ. Nothing is validated here: saving
 * does that with the runner's library. Texts use `\n` line endings.
 */

export interface InputRow {
  name: string;
  description: string;
  default: string;
  /** `null`: not set, required without a default. */
  required: boolean | null;
}

export interface TriggerRow {
  schedule: string;
  timezone: string;
}

export interface ScriptForm {
  name: string;
  description: string;
  harness: string;
  model: string;
  /** One tool per line. */
  tools: string;
  inputs: InputRow[];
  target: string;
  outputPath: string;
  timeout: string;
  triggers: TriggerRow[];
  prompt: string;
}

export type TextKey = "name" | "description" | "harness" | "model" | "timeout";

interface Parts {
  /** The first line, `---` with its line break. */
  open: string;
  front: string;
  /** The closing `---` line with its line break. */
  close: string;
  body: string;
}

/** The split of the library: the first line is `---`, the next `---` line ends the frontmatter. */
function split(text: string): Parts | null {
  const lines = text.split(/(?<=\n)/);
  const delimiter = (line: string) => line.replace(/^﻿/, "").trimEnd() === "---";
  if (lines.length === 0 || !delimiter(lines[0])) return null;
  const end = lines.findIndex((line, i) => i > 0 && delimiter(line));
  if (end < 0) return null;
  return {
    open: lines[0],
    front: lines.slice(1, end).join(""),
    close: lines[end],
    body: lines.slice(end + 1).join(""),
  };
}

function frontmatter(parts: Parts): Document | null {
  const doc = parseDocument(parts.front);
  if (doc.errors.length > 0) return null;
  try {
    // an alias without its anchor parses, but cannot be read or written
    doc.toJS();
  } catch {
    return null;
  }
  return doc.contents === null || isMap(doc.contents) ? doc : null;
}

/** The prompt as the text area shows it: without the blank line after `---` and the last break. */
function promptOf(body: string): string {
  return body.replace(/^\n/, "").replace(/\n$/, "");
}

function asText(value: unknown): string {
  if (value === undefined || value === null) return "";
  return typeof value === "object" ? JSON.stringify(value) : String(value as string);
}

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

/** The form values of `text`; `null` when its frontmatter cannot be shown as a form. */
export function readForm(text: string): ScriptForm | null {
  const parts = split(text);
  const doc = parts && frontmatter(parts);
  if (!parts || !doc) return null;
  const data = record(doc.toJS());
  const output = record(data["output"]);
  const tools = data["tools"];
  const triggers = data["triggers"];
  return {
    name: asText(data["name"]),
    description: asText(data["description"]),
    harness: asText(data["harness"]),
    model: asText(data["model"]),
    tools: Array.isArray(tools) ? tools.map(asText).join("\n") : asText(tools),
    inputs: Object.entries(record(data["inputs"])).map(([name, value]) => {
      const input = record(value);
      const required = input["required"];
      return {
        name,
        description: asText(input["description"]),
        default: asText(input["default"]),
        required: typeof required === "boolean" ? required : null,
      };
    }),
    target: asText(output["target"]),
    outputPath: asText(output["path"]),
    timeout: asText(data["timeout"]),
    triggers: (Array.isArray(triggers) ? triggers : []).map((value) => ({
      schedule: asText(record(value)["schedule"]),
      timezone: asText(record(value)["timezone"]),
    })),
    prompt: promptOf(parts.body),
  };
}

/** `text` with its frontmatter changed by `change`; unchanged when it is not a form. */
function edit(text: string, change: (doc: Document) => void): string {
  const parts = split(text);
  const doc = parts && frontmatter(parts);
  if (!parts || !doc) return text;
  if (doc.contents === null) doc.contents = doc.createNode({}) as never;
  change(doc);
  const empty = isMap(doc.contents) && doc.contents.items.length === 0;
  const front = empty ? "" : doc.toString({ lineWidth: 0, flowCollectionPadding: false });
  return parts.open + front + parts.close + parts.body;
}

/** Sets the value at `path`, keeping the quoting of the scalar it replaces. */
function put(doc: Document, path: (string | number)[], value: string | boolean): void {
  const node = doc.getIn(path, true);
  if (isScalar(node)) {
    node.value = value;
    if (typeof value !== "string") node.type = Scalar.PLAIN;
  } else {
    doc.setIn(path, value);
  }
}

/** Removes the key at `path`, and its parent mapping once that is empty. */
function drop(doc: Document, path: (string | number)[]): void {
  if (!doc.hasIn(path)) return;
  doc.deleteIn(path);
  const parent = path.slice(0, -1);
  const left = parent.length > 0 ? doc.getIn(parent, true) : undefined;
  if (isMap(left) && left.items.length === 0 && parent[0] === "output") doc.deleteIn(parent);
}

/** An empty mapping (`{}`) that gets its first key is written as a block. */
function open(doc: Document, path: string[]): void {
  const node = doc.getIn(path, true);
  if (isMap(node) && node.items.length === 0) node.flow = false;
}

/** Sets `path` to `value`; an empty value removes the key. A parent that is no mapping is replaced. */
function assign(doc: Document, path: (string | number)[], value: string): void {
  if (value === "") return drop(doc, path);
  for (let i = 1; i < path.length; i++) {
    const parent = path.slice(0, i);
    const node = doc.getIn(parent, true);
    if (node !== undefined && !isMap(node) && !isSeq(node)) doc.setIn(parent, doc.createNode({}));
  }
  put(doc, path, value);
}

export function setText(text: string, key: TextKey, value: string): string {
  return edit(text, (doc) => assign(doc, [key], value));
}

export function setOutput(text: string, key: "target" | "path", value: string): string {
  return edit(text, (doc) => assign(doc, ["output", key], value));
}

/** `lines` holds one tool per line; blank lines do not count. */
export function setTools(text: string, lines: string): string {
  const tools = lines.split("\n").filter((line) => line.trim() !== "");
  return edit(text, (doc) => {
    const old = doc.get("tools", true);
    const flow = isSeq(old) ? old.flow : true;
    const node = doc.createNode(tools);
    node.flow = flow;
    if (isSeq(old)) node.comment = old.comment;
    doc.set("tools", node);
  });
}

export function setPrompt(text: string, prompt: string): string {
  const parts = split(text);
  if (!parts) return text;
  const close = parts.close.endsWith("\n") ? parts.close : `${parts.close}\n`;
  return `${parts.open}${parts.front}${close}\n${prompt}\n`;
}

/** The first of `input`, `input_2`, … that no input has. */
export function addInput(text: string): string {
  return edit(text, (doc) => {
    if (!isMap(doc.get("inputs", true))) doc.set("inputs", doc.createNode({}));
    let name = "input";
    for (let n = 2; doc.hasIn(["inputs", name]); n++) name = `input_${n}`;
    doc.setIn(["inputs", name], doc.createNode({}));
  });
}

/** Renames an input in its place; unchanged when `to` is empty or taken. */
export function renameInput(text: string, from: string, to: string): string {
  return edit(text, (doc) => {
    const inputs = doc.get("inputs", true);
    if (!isMap(inputs) || to === "" || inputs.has(to)) return;
    const pair = inputs.items.find((p) => String(isScalar(p.key) ? p.key.value : p.key) === from);
    if (pair) pair.key = doc.createNode(to);
  });
}

export function setInput(
  text: string,
  name: string,
  key: "description" | "default",
  value: string,
): string {
  return edit(text, (doc) => {
    open(doc, ["inputs", name]);
    assign(doc, ["inputs", name, key], value);
  });
}

export function setRequired(text: string, name: string, required: boolean | null): string {
  return edit(text, (doc) => {
    if (required === null) return drop(doc, ["inputs", name, "required"]);
    if (!isMap(doc.getIn(["inputs", name], true))) {
      doc.setIn(["inputs", name], doc.createNode({}));
    }
    open(doc, ["inputs", name]);
    put(doc, ["inputs", name, "required"], required);
  });
}

export function removeInput(text: string, name: string): string {
  return edit(text, (doc) => {
    doc.deleteIn(["inputs", name]);
    const inputs = doc.get("inputs", true);
    if (isMap(inputs) && inputs.items.length === 0) doc.delete("inputs");
  });
}

export function addTrigger(text: string): string {
  return edit(text, (doc) => {
    if (!isSeq(doc.get("triggers", true))) doc.set("triggers", doc.createNode([]));
    const list = doc.get("triggers", true);
    if (isSeq(list)) list.flow = false;
    doc.addIn(["triggers"], doc.createNode({ schedule: "0 9 * * 1", timezone: "UTC" }));
  });
}

export function setTrigger(
  text: string,
  index: number,
  key: keyof TriggerRow,
  value: string,
): string {
  return edit(text, (doc) => assign(doc, ["triggers", index, key], value));
}

export function removeTrigger(text: string, index: number): string {
  return edit(text, (doc) => {
    doc.deleteIn(["triggers", index]);
    const list = doc.get("triggers", true);
    if (isSeq(list) && list.items.length === 0) doc.delete("triggers");
  });
}
