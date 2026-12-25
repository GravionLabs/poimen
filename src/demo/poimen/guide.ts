// The review guide of the demo (`changes_guide`). It names two of the three changed files of
// `CHANGES`, so the third shows under "Not in the guide".
export const GUIDE = {
  state: "ok",
  head: "1a2b3c4",
  stale: false,
  fingerprints: {
    "angular.json":
      "4f2a9c1d7b3e8a605c9f1e2d4b7a8c3f6e1d0a9b8c7d6e5f4a3b2c1d0e9f8a7b",
    "src/demo/kit/backend.ts":
      "9b1c4e7a2d5f8c0b3a6e9d2f5c8b1a4e7d0c3f6a9b2e5d8c1f4a7b0e3d6c9f2a",
  },
  guide: {
    version: 1,
    sha: "1a2b3c4",
    source: "write-review-guide",
    summary: "Adds a demo backend, so the app runs in a browser without Tauri.",
    steps: [
      {
        title: "The serve configuration",
        text: "Start here: the demo gets its own port.",
        refs: [{ file: "angular.json", line: 4 }],
      },
      {
        title: "The backend",
        text: "It answers the commands of the app.\nA command without an answer fails the run.",
        refs: [{ file: "src/demo/kit/backend.ts", line: 1, endLine: 12 }],
      },
    ],
  },
};
