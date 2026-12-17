import { HOME } from "./data";

/** The gh-aw runs on GitHub Actions of the Runs view (`github_aw_runs`). */
export const CLOUD_RUNS = {
  extensionMissing: false,
  repos: [
    {
      key: "github.com/acme/poimen",
      name: "acme/poimen",
      root: `${HOME}/code/poimen`,
      error: null,
      runs: [
        {
          id: 2,
          attempt: 1,
          workflow: "triage",
          engine: "claude",
          event: "issue_comment",
          actor: "octocat",
          state: "running",
          startedAt: "2026-11-21T09:58:00Z",
          durationSecs: null,
          url: "https://github.com/acme/poimen/actions/runs/2",
          detail: null,
        },
        {
          id: 1,
          attempt: 1,
          workflow: "daily-report",
          engine: "copilot",
          event: "schedule",
          actor: "octocat",
          state: "success",
          startedAt: "2026-11-21T06:00:00Z",
          durationSecs: 312,
          url: "https://github.com/acme/poimen/actions/runs/1",
          detail: {
            tokens: 182344,
            aiCredits: 4.25,
            created: [
              { kind: "create_issue", url: "https://github.com/acme/poimen/issues/7", number: 7 },
            ],
            staged: false,
            preview: null,
          },
        },
      ],
    },
  ],
};
