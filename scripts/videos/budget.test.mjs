import { describe, expect, it } from "vitest";
import { overBudget } from "./budget.mjs";

describe("overBudget", () => {
  it("passes files at or under their budget", () => {
    expect(
      overBudget([
        { file: "site/public/videos/app-tour.webm", bytes: 3_145_728 },
        { file: "site/public/videos/app-tour.mp4", bytes: 1_000_000 },
        { file: "site/public/videos/app-tour.gif", bytes: 6_291_456 },
      ]),
    ).toEqual([]);
  });

  it("names each file over its budget with both sizes", () => {
    expect(
      overBudget([
        { file: "site/public/videos/app-tour.webm", bytes: 3_145_729 },
        { file: "site/public/videos/app-tour.mp4", bytes: 2_000_000 },
        { file: "site/public/videos/app-tour.gif", bytes: 7_340_032 },
      ]),
    ).toEqual([
      "app-tour.webm: 3.0 MB exceeds the budget of 3.0 MB",
      "app-tour.gif: 7.0 MB exceeds the budget of 6.0 MB",
    ]);
  });

  it("applies the 3 MB budget to mp4, not the 6 MB one of gif", () => {
    expect(overBudget([{ file: "console.MP4", bytes: 4_194_304 }])).toEqual([
      "console.MP4: 4.0 MB exceeds the budget of 3.0 MB",
    ]);
  });

  it("refuses a format without a budget", () => {
    expect(overBudget([{ file: "app-tour.mov", bytes: 1 }])).toEqual([
      "app-tour.mov: no budget for this format",
    ]);
  });
});
