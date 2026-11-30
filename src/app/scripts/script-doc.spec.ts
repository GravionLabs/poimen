import { describe, expect, it } from "vitest";
import {
  addInput,
  addTrigger,
  readForm,
  removeInput,
  removeTrigger,
  renameInput,
  setInput,
  setOutput,
  setPrompt,
  setRequired,
  setText,
  setTools,
  setTrigger,
} from "./script-doc";

const FULL = `---
# keep me
name: review
description: "Reviews"
harness: claude
model: sonnet
tools: [Read, "Bash(git status)"]
inputs:
  audience:
    description: Who
    default: developers
output:
  target: file
  path: out.md
timeout: 5m
triggers:
  - schedule: "0 9 * * 1"
    timezone: Europe/Berlin
color: blue
---

Review {file}.
`;

describe("readForm", () => {
  it("reads every key of ADR 0019 and the prompt", () => {
    expect(readForm(FULL)).toEqual({
      name: "review",
      description: "Reviews",
      harness: "claude",
      model: "sonnet",
      tools: "Read\nBash(git status)",
      inputs: [{ name: "audience", description: "Who", default: "developers", required: null }],
      target: "file",
      outputPath: "out.md",
      timeout: "5m",
      triggers: [{ schedule: "0 9 * * 1", timezone: "Europe/Berlin" }],
      prompt: "Review {file}.",
    });
  });

  it("is empty for missing keys and an empty frontmatter", () => {
    const form = readForm("---\n---\nDo it.");
    expect(form).toMatchObject({ name: "", tools: "", inputs: [], triggers: [], prompt: "Do it." });
  });

  it("is no form without frontmatter, with broken YAML or with a list", () => {
    for (const text of [
      "Prompt",
      "---\nname: a\n",
      "---\na: [\n---\nx",
      "---\n- a\n---\nx",
      "---\na: *b\n---\nx",
    ]) {
      expect(readForm(text), text).toBeNull();
      expect(setText(text, "name", "b"), text).toBe(text);
    }
  });
});

describe("writing the form into the text", () => {
  it("changes one key and keeps comments, quoting, unknown keys and the prompt", () => {
    expect(setText(FULL, "description", "Reads the diff")).toBe(
      FULL.replace('"Reviews"', '"Reads the diff"'),
    );
  });

  it("removes a key that is cleared and adds one that is new", () => {
    const cleared = setText(FULL, "model", "");
    expect(cleared).not.toContain("model:");
    expect(setText("---\nname: a\n---\nx\n", "timeout", "90s")).toBe(
      "---\nname: a\ntimeout: 90s\n---\nx\n",
    );
  });

  it("quotes a value that YAML would read as something else", () => {
    const text = setText("---\nname: a\n---\nx\n", "description", "true: # no");
    expect(readForm(text)?.description).toBe("true: # no");
    expect(readForm(setText(text, "name", "1"))?.name).toBe("1");
    expect(setText(text, "name", "1")).toContain('name: "1"');
  });

  it("writes the tools as a list without blank lines", () => {
    expect(setTools(FULL, "Read\n\nGrep\n")).toContain("tools: [Read, Grep]\n");
    expect(setTools("---\nname: a\n---\nx\n", "")).toContain("tools: []\n");
  });

  it("writes the output and drops an emptied mapping", () => {
    expect(readForm(setOutput(FULL, "target", "append"))?.target).toBe("append");
    const none = setOutput(setOutput(FULL, "target", ""), "path", "");
    expect(none).not.toContain("output:");
    expect(setOutput("---\noutput: 3\n---\nx\n", "target", "show")).toContain("target: show");
  });

  it("keeps the prompt as typed, with new lines at its ends", () => {
    for (const prompt of ["one", "one\n", "\ntwo\n\n---\nthree", ""]) {
      const text = setPrompt(FULL, prompt);
      expect(readForm(text)?.prompt, JSON.stringify(prompt)).toBe(prompt);
      expect(text.startsWith(FULL.slice(0, FULL.indexOf("\nReview")))).toBe(true);
    }
    expect(setPrompt("---\nname: a\n---", "p")).toBe("---\nname: a\n---\n\np\n");
  });

  it("adds, renames, edits and removes inputs", () => {
    let text = addInput(addInput("---\nname: a\n---\nx\n"));
    expect(readForm(text)?.inputs.map((i) => i.name)).toEqual(["input", "input_2"]);
    text = renameInput(text, "input", "topic");
    expect(renameInput(text, "input_2", "topic")).toBe(text);
    expect(renameInput(text, "input_2", "")).toBe(text);
    text = setInput(text, "topic", "default", "x");
    text = setRequired(text, "topic", true);
    expect(readForm(text)?.inputs[0]).toEqual({
      name: "topic",
      description: "",
      default: "x",
      required: true,
    });
    text = setRequired(text, "topic", null);
    expect(text).not.toContain("required");
    text = removeInput(removeInput(text, "topic"), "input_2");
    expect(text).not.toContain("inputs");
  });

  it("adds, edits and removes triggers", () => {
    let text = addTrigger("---\nname: a\n---\nx\n");
    text = setTrigger(text, 0, "timezone", "Europe/Berlin");
    expect(readForm(text)?.triggers).toEqual([
      { schedule: "0 9 * * 1", timezone: "Europe/Berlin" },
    ]);
    expect(removeTrigger(text, 0)).toBe("---\nname: a\n---\nx\n");
  });
});
