// The review guide of the demo (`changes_guide`). It names two of the three changed files of
// `CHANGES`, so the third shows under "Not in the guide".
export const GUIDE = {
  state: "ok",
  head: "1a2b3c4",
  stale: false,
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
