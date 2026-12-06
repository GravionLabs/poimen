import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { RunEventRow } from "./deliver-status";

const FIXTURE = "src-tauri/crates/poimen-core/fixtures/deliver-run.jsonl";

describe("deliver.worker rows (#1738)", () => {
  it("reads the worker of a row as the backend serializes it", () => {
    const row = JSON.parse(
      `{"seq":5,"ts":null,"type":"deliver.worker","tone":"neutral","task":"issue-101",` +
        `"step":"implement","outcome":null,"link":null,` +
        `"worker":{"name":"implement #101","role":"implement","handle":"t11"}}`,
    ) as RunEventRow;
    expect(row.task).toBe("issue-101");
    expect(row.worker).toEqual({ name: "implement #101", role: "implement", handle: "t11" });
    expect(row.worker?.session).toBeUndefined();
  });

  it("finds two tasks and three workers in the shared run fixture", () => {
    const events = readFileSync(FIXTURE, "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l) as { type: string; data?: { deliver?: { issue: number } } });
    const workers = events.filter((e) => e.type === "deliver.worker");
    expect(workers).toHaveLength(3);
    expect(new Set(workers.map((w) => w.data?.deliver?.issue))).toEqual(new Set([101, 102]));
  });
});
