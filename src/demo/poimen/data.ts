// The fixed demo state of the screenshots (#1109): spaces, terminals, runs, machines. Times are
// relative to {@link NOW}, the instant the runner fixes the clock to.
import type { Snapshot, Terminal } from "../../app/core/snapshot";

/** The fixed clock of the screenshots (the runner sets it, the data counts back from it). */
export const NOW = Date.parse("2026-11-21T10:00:00Z");
const ago = (minutes: number): number => NOW - minutes * 60_000;

export const HOME = "/Users/demo";

const term = (id: string, tab: string, space: string, over: Partial<Terminal> = {}): Terminal => ({
  terminal_id: id,
  tab_id: tab,
  space_id: space,
  agent_status: "unknown",
  focused: false,
  survives_restart: true,
  ...over,
});

/** The lane of a space on the space board (#1603): the snapshot carries it, the `Space` type does not. */
const placed = (status: string, status_order = 1) => ({ status, status_order });

const leaf = (id: string) => ({ kind: "terminal" as const, terminal_id: id });

export const SNAPSHOT: Snapshot = {
  spaces: [
    {
      space_id: "s1",
      label: "poimen",
      number: 1,
      agent_status: "working",
      cwd: `${HOME}/code/poimen`,
      ...placed("in-progress"),
    },
    {
      space_id: "s2",
      label: "billing-api",
      number: 2,
      agent_status: "blocked",
      cwd: `${HOME}/code/billing-api`,
      ...placed("in-review"),
    },
    {
      space_id: "s3",
      label: "docs",
      number: 3,
      agent_status: "done",
      cwd: `${HOME}/code/docs`,
      ...placed("done"),
    },
    {
      space_id: "s4",
      label: "infra",
      number: 4,
      agent_status: "unknown",
      cwd: `${HOME}/code/infra`,
    },
  ],
  tabs: [
    {
      tab_id: "tab1",
      space_id: "s1",
      label: "claude",
      number: 1,
      agent_status: "working",
      root: {
        kind: "split",
        split_id: "sp1",
        direction: "right",
        ratio: 0.62,
        children: [leaf("t1"), leaf("t2")],
      },
      active_terminal: "t1",
    },
    {
      tab_id: "tab2",
      space_id: "s1",
      label: "tests",
      number: 2,
      agent_status: "unknown",
      root: leaf("t3"),
      active_terminal: "t3",
    },
    {
      tab_id: "tab3",
      space_id: "s2",
      label: "claude",
      number: 1,
      agent_status: "blocked",
      root: leaf("t4"),
      active_terminal: "t4",
    },
    {
      tab_id: "tab4",
      space_id: "s3",
      label: "copilot",
      number: 1,
      agent_status: "done",
      root: leaf("t5"),
      active_terminal: "t5",
    },
    {
      tab_id: "tab5",
      space_id: "s4",
      label: "shell",
      number: 1,
      agent_status: "unknown",
      root: leaf("t6"),
      active_terminal: "t6",
    },
  ],
  terminals: [
    term("t1", "tab1", "s1", {
      agent: "claude",
      hook_agent: "claude",
      agent_session: { value: "demo-session-1" },
      agent_status: "working",
      agent_progress: 60,
      agent_title: "Add the demo backend",
      agent_status_since: ago(12),
      agent_reported_at: ago(1),
      cwd: `${HOME}/code/poimen`,
      focused: true,
      program: "claude",
      label: "claude",
    }),
    term("t2", "tab1", "s1", { cwd: `${HOME}/code/poimen`, program: "zsh", label: "shell" }),
    term("t7", "tab1", "s1", {
      agent: "claude",
      hook_agent: "claude",
      agent_session: { value: "demo-session-2" },
      agent_status: "done",
      started_by: "t1",
      agent_status_since: ago(4),
      cwd: `${HOME}/code/poimen`,
      label: "review",
      program: "claude",
    }),
    term("t3", "tab2", "s1", {
      cwd: `${HOME}/code/poimen`,
      program: "pnpm",
      label: "tests",
      listening_ports: [4200],
    }),
    term("t4", "tab3", "s2", {
      agent: "claude",
      hook_agent: "claude",
      agent_session: { value: "demo-session-3" },
      agent_status: "blocked",
      agent_kind: "permission",
      agent_message: "Allow `cargo test -p billing`?",
      agent_message_at: ago(3),
      agent_status_since: ago(3),
      cwd: `${HOME}/code/billing-api`,
      program: "claude",
      label: "claude",
    }),
    term("t5", "tab4", "s3", {
      agent: "copilot",
      hook_agent: "copilot",
      agent_session: { value: "demo-session-4" },
      agent_status: "done",
      agent_message: "Rewrote the install guide",
      agent_message_at: ago(20),
      agent_status_since: ago(20),
      cwd: `${HOME}/code/docs`,
      program: "copilot",
      label: "copilot",
    }),
    term("t6", "tab5", "s4", { cwd: `${HOME}/code/infra`, program: "zsh", label: "shell" }),
  ],
};

/** `repo_info` per directory (branch, worktree, dirty, ahead). */
export const REPOS: Record<
  string,
  { branch: string; dirty?: number; ahead?: number; behind?: number; worktree?: boolean }
> = {
  [`${HOME}/code/poimen`]: { branch: "feat/1109-demo-screenshots", dirty: 7, ahead: 3, behind: 0 },
  [`${HOME}/code/billing-api`]: { branch: "fix/412-rounding", dirty: 2, ahead: 1, behind: 0 },
  [`${HOME}/code/docs`]: { branch: "main", dirty: 0, ahead: 0, behind: 0 },
  [`${HOME}/code/infra`]: { branch: "main", dirty: 0, ahead: 0, behind: 2 },
};

/** The pull request of the poimen branch (`branch_pulls`) and its check runs (`github_pull_detail`). */
export const BRANCH_PULL = {
  number: 1112,
  title: "feat(demo): a demo backend for the screenshots",
  url: "https://github.com/acme/poimen/pull/1112",
  state: "open",
  isDraft: false,
  checks: { state: "failing", passed: 2, failed: 1, pending: 0 },
};
export const PULL_CHECKS = [
  { name: "frontend", state: "passing", url: null },
  { name: "ratchets", state: "passing", url: null },
  { name: "e2e", state: "failing", url: "https://github.com/acme/poimen/actions/runs/1" },
];

/** The terminals another client (the console) controls: the app opens them read-only (`takeover` view). */
export const CONTROLLED_ELSEWHERE = new Set(["t6"]);

/** The text a terminal shows once opened (ANSI), by terminal id. */
export const SCREENS: Record<string, string[]> = {
  t1: [
    "\x1b[1;36m● Claude Code\x1b[0m  \x1b[2mopus · ~/code/poimen\x1b[0m",
    "",
    "\x1b[1m>\x1b[0m Add a demo backend for the screenshots, see #1109",
    "",
    "\x1b[32m●\x1b[0m I'll read \x1b[1msrc/app/core/tauri.ts\x1b[0m first, the only place that talks to Tauri.",
    "",
    "\x1b[32m●\x1b[0m \x1b[1mRead\x1b[0m(src/app/core/tauri.ts)",
    "  \x1b[2m⎿  Read 81 lines\x1b[0m",
    "",
    "\x1b[32m●\x1b[0m \x1b[1mWrite\x1b[0m(src/demo/kit/backend.ts)",
    "  \x1b[2m⎿  Wrote 74 lines\x1b[0m",
    "",
    "\x1b[33m✻\x1b[0m Wiring the answers… \x1b[2m(12s · esc to interrupt)\x1b[0m",
  ],
  t2: [
    "\x1b[1;32m~/code/poimen\x1b[0m \x1b[34mfeat/1109-demo-screenshots\x1b[0m \x1b[33m*\x1b[0m",
    "\x1b[1;35m❯\x1b[0m git status -s",
    " \x1b[31mM\x1b[0m angular.json",
    "\x1b[31m??\x1b[0m src/demo/",
    "\x1b[1;35m❯\x1b[0m ",
  ],
  t3: [
    "\x1b[2m$ pnpm test\x1b[0m",
    " \x1b[32m✓\x1b[0m src/demo/kit/backend.spec.ts \x1b[2m(6 tests)\x1b[0m",
    " \x1b[32m✓\x1b[0m src/app/core/settings.spec.ts \x1b[2m(41 tests)\x1b[0m",
    "",
    " Test Files  \x1b[32m2 passed\x1b[0m (2)",
  ],
  t4: [
    "\x1b[1;36m● Claude Code\x1b[0m  \x1b[2msonnet · ~/code/billing-api\x1b[0m",
    "",
    "\x1b[1m>\x1b[0m Fix the rounding of partial refunds, #412",
    "",
    "\x1b[32m●\x1b[0m \x1b[1mBash\x1b[0m(cargo test -p billing)",
    "",
    "  \x1b[33mDo you want to proceed?\x1b[0m",
    "  \x1b[1;36m❯ 1. Yes\x1b[0m",
    "    2. Yes, and don't ask again for cargo test commands",
    "    3. No",
  ],
  t5: [
    "\x1b[1;35m● GitHub Copilot CLI\x1b[0m",
    "",
    "\x1b[32m✓\x1b[0m Rewrote the install guide (3 files changed)",
    "\x1b[2mDone in 4m 12s\x1b[0m",
  ],
  t6: ["\x1b[1;32m~/code/infra\x1b[0m \x1b[34mmain\x1b[0m", "\x1b[1;35m❯\x1b[0m "],
  t7: [
    "\x1b[1;36m● Claude Code\x1b[0m  \x1b[2mreview agent\x1b[0m",
    "",
    "\x1b[32m✓\x1b[0m No blocking findings.",
  ],
};

/** Paired phones of the settings page "Phones" (ADR 0037). */
export const DEVICES = [
  {
    id: "dev-1",
    name: "Pixel 9",
    public_key: "ZGV2aWNlLWtleS0x",
    paired_at: 1_765_000_000_000,
    last_seen: 1_765_800_000_000,
    allow_approvals: false,
  },
];

/** A pairing offer; its expiry is set when the demo answers. */
export const PAIR_OFFER = {
  offer_id: "pair-1",
  uri: "poimen-pair:v1?relay=wss%3A%2F%2Frelay.example.com&machine=66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925&key=c2VydmVyLWtleQ&id=pair-1&secret=ZGVtbw&expires=0",
  relay_url: "wss://relay.example.com",
  machine_id: "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925",
  server_public_key: "c2VydmVyLWtleQ==",
};

export const MACHINES = [
  {
    name: "build-box",
    ssh: "build-box",
    reposDir: "~/src/{owner}/{repo}",
    state: "connected",
    serverVersion: "0.31.0",
  },
  {
    name: "gpu-lab",
    ssh: "ops@gpu-lab.example.net",
    reposDir: "~/src/{owner}/{repo}",
    state: "offline",
    error: "ssh: connect to host gpu-lab.example.net port 22: Connection timed out",
  },
];

/** What `machine_snapshot` answers for the connected machine (its own, unqualified ids). */
export const MACHINE_SNAPSHOT: Snapshot = {
  spaces: [
    {
      space_id: "s1",
      label: "ci-runner",
      number: 1,
      agent_status: "working",
      cwd: "/home/demo/src/acme/ci-runner",
      ...placed("in-progress", 2),
    },
  ],
  tabs: [
    {
      tab_id: "tab1",
      space_id: "s1",
      label: "claude",
      number: 1,
      agent_status: "working",
      root: { kind: "terminal", terminal_id: "t1" },
      active_terminal: "t1",
    },
  ],
  terminals: [
    term("t1", "tab1", "s1", {
      agent: "claude",
      hook_agent: "claude",
      agent_session: { value: "remote-session-1" },
      agent_status: "working",
      agent_status_since: ago(6),
      cwd: "/home/demo/src/acme/ci-runner",
      program: "claude",
      label: "claude",
    }),
  ],
};

export const HARNESSES = [
  {
    id: "claude",
    command: ["claude"],
    accountEnv: "CLAUDE_CONFIG_DIR",
    models: ["opus", "sonnet", "haiku"],
    defaultModel: null,
    exitInput: "/exit",
    resumeArgs: ["--resume", "{session}"],
    printArgs: ["-p"],
    slashSkills: true,
    available: true,
  },
  {
    id: "copilot",
    command: ["copilot"],
    models: [],
    defaultModel: null,
    exitInput: "/exit",
    resumeArgs: ["--resume={session}"],
    printArgs: ["-p"],
    slashSkills: true,
    available: true,
  },
];

const iso = (minutes: number): string => new Date(ago(minutes)).toISOString();
const issue = (n: number, title: string) => ({
  kind: "github.issue",
  id: `#${n}`,
  title: `#${n} ${title}`,
  url: `https://github.com/acme/poimen/issues/${n}`,
});

/** The run the Runs view shows: a milestone with two delivered issues, one in progress, one waiting for the user. */
export const RUN = {
  run: "20261121T083000-4711",
  status: "running",
  updated: iso(1),
  subject: {
    kind: "github.milestone",
    id: "M031",
    title: "M031 Workbench polish",
    url: "https://github.com/acme/poimen/milestone/31",
  },
  progress: { done: 2, total: 5, label: "issues" },
  tone: "info",
  needsYou: true,
  agent: { harness: "claude", model: "opus" },
  host: { "poimen.terminal": "t1" },
  tasks: [
    {
      task: "#1109",
      parent: null,
      subject: issue(1109, "docs(site): new screenshots from component fixtures"),
      step: { name: "implement", n: 3, total: 5, text: "Writing the demo backend" },
      progress: null,
      links: [],
    },
  ],
  finished: {
    succeeded: [
      {
        task: "#1101",
        subject: issue(1101, "feat(sidebar): space cards"),
        reason: null,
        text: "Merged",
        links: [
          { rel: "pull-request", url: "https://github.com/acme/poimen/pull/1120", title: "#1120" },
        ],
      },
      {
        task: "#1102",
        subject: issue(1102, "feat(tabs): tab strip in the shell"),
        reason: null,
        text: "Merged",
        links: [
          { rel: "pull-request", url: "https://github.com/acme/poimen/pull/1121", title: "#1121" },
        ],
      },
    ],
  },
  attentions: [
    {
      id: "a1",
      task: "#1105",
      reason: "needs-decision",
      text: "#1105 asks which tooltip delay to use",
      tone: "warning",
      needsYou: true,
      links: [],
    },
  ],
  links: [],
  events: [
    { seq: 1, ts: iso(95), type: "run.started", tone: "info", subject: "M031 Workbench polish" },
    {
      seq: 2,
      ts: iso(80),
      type: "task.started",
      tone: "info",
      task: "#1101",
      subject: "#1101 feat(sidebar): space cards",
    },
    {
      seq: 3,
      ts: iso(55),
      type: "task.finished",
      tone: "success",
      task: "#1101",
      outcome: "succeeded",
      text: "Merged",
    },
    {
      seq: 4,
      ts: iso(50),
      type: "task.started",
      tone: "info",
      task: "#1102",
      subject: "#1102 feat(tabs): tab strip in the shell",
    },
    {
      seq: 5,
      ts: iso(30),
      type: "task.finished",
      tone: "success",
      task: "#1102",
      outcome: "succeeded",
      text: "Merged",
    },
    {
      seq: 6,
      ts: iso(28),
      type: "attention.raised",
      tone: "warning",
      task: "#1105",
      text: "#1105 asks which tooltip delay to use",
    },
    {
      seq: 7,
      ts: iso(26),
      type: "task.started",
      tone: "info",
      task: "#1109",
      subject: "#1109 docs(site): new screenshots from component fixtures",
    },
    { seq: 8, ts: iso(12), type: "task.step", tone: "neutral", task: "#1109", step: "implement" },
  ],
};

export const MACHINE_CHECK = {
  version: "0.31.0",
  protocol: 1,
  checks: [
    { id: "ssh", status: "ok", detail: "connected as demo", fix: null },
    { id: "poimen-server", status: "ok", detail: "0.31.0", fix: null },
    { id: "git", status: "ok", detail: "2.47.1", fix: null },
    { id: "gh", status: "warning", detail: "not signed in", fix: "gh auth login" },
    { id: "claude", status: "ok", detail: "2.1.0", fix: null },
  ],
};

const gh = (n: number, title: string, labels: string[], over: Record<string, unknown> = {}) => ({
  number: n,
  title,
  url: `https://github.com/acme/poimen/issues/${n}`,
  state: "OPEN",
  labels,
  assignees: [],
  milestone: "M031 Workbench polish",
  parent: null,
  subTotal: 0,
  subCompleted: 0,
  prs: [],
  ...over,
});

export const MILESTONES = [
  {
    number: 31,
    title: "M031 Workbench polish",
    url: "https://github.com/acme/poimen/milestone/31",
    dueOn: "2026-11-30T00:00:00Z",
    description: "Sidebar, tabs and tooltips",
    open: 3,
    closed: 2,
    current: true,
  },
];

export const OPEN_ISSUES = [
  gh(1105, "[PBI] feat(ui): tooltip delay", ["pbi"]),
  gh(1109, "[PBI] docs(site): new screenshots from component fixtures", ["pbi"], {
    assignees: ["demo"],
  }),
  gh(1110, "[Bug] fix(sidebar): card height jumps while an agent works", ["bug"]),
];

export const CLOSED_ISSUES = [
  gh(1101, "[PBI] feat(sidebar): space cards", ["pbi"], { state: "CLOSED" }),
  gh(1102, "[PBI] feat(tabs): tab strip in the shell", ["pbi"], { state: "CLOSED" }),
];

/** The skill the palette offers in the poimen repository. */
export const DETECTED = [{ source: "skills", name: "deliver", description: "Ship an issue" }];

/** One script of the Scripts tab. */
const script = (dir: string, name: string, more: Record<string, unknown>) => ({
  path: `${dir}/${name}.md`,
  fileName: `${name}.md`,
  name,
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  needsScheduleConsent: false,
  droppedTools: [],
  trust: null,
  inputs: [],
  usesFile: false,
  usesSelection: false,
  ...more,
});

/** The answer of `scripts_list`; with `project` for the poimen repository. */
export function scriptList(project: boolean) {
  const projectDir = `${HOME}/code/poimen/.agents/scripts`;
  const userDir = `${HOME}/.config/agent-scripts/scripts`;
  return {
    projectDir: project ? projectDir : null,
    projectDirExists: project,
    userDir,
    project: project
      ? [
          script(projectDir, "review", {
            description: "Reviews the changes of the branch",
            triggers: ["schedule 0 9 * * 1-5 (Europe/Zurich)"],
            trust: "trusted",
          }),
          script(projectDir, "release-notes", {
            description: "Drafts the release notes",
            trust: "untrusted",
          }),
          script(projectDir, "triage", {
            errors: ['timeout: "3h" is longer than 2h'],
            trust: "changed",
          }),
          script(`${HOME}/code/poimen/.github/workflows`, "issue-triage", {
            description: "Suggests labels for an issue",
            trust: "trusted",
            ghAw: true,
            compiled: true,
            needsEvent: true,
            pullRefusal:
              "${{ github.event.issue.number }} has no value: the run is for a pull request",
          }),
          script(`${HOME}/code/poimen/.github/workflows`, "pr-summary", {
            description: "Summarizes a pull request",
            trust: "trusted",
            ghAw: true,
            needsEvent: true,
            issueRefusal:
              "${{ github.event.pull_request.number }} has no value: the run is for an issue",
          }),
        ]
      : [],
    user: [
      script(userDir, "review", {
        description: "My own review",
        hidden: "Hidden: the project script review.md has the same name and replaces it",
      }),
      script(userDir, "summarize-file", { description: "Summary of a file in five bullet points" }),
    ],
    errors: [],
  };
}

/** The answer of `scripts_read`: the text of any script of the list. */
export function scriptFile(file: string) {
  return {
    path: `${HOME}/code/poimen/.agents/scripts/${file}`,
    text: `---\nname: ${file.replace(/\.md$/, "")}\ndescription: Reviews the changes of the branch\nharness: claude\nmodel: sonnet\ntools: [Read, "Bash(git diff:*)"]\ninputs:\n  focus:\n    description: What to look at\n    default: correctness\noutput: { target: show }\ntimeout: 5m\n---\n\nReview the changes of the branch in {dir}. Look at {focus}.\n`,
  };
}

/** The Changes tab of the poimen repository: the changed files and the content of each. */
export const CHANGES = {
  base: "main",
  scope: "base",
  from: "1a2b3c4",
  files: [
    ["angular.json", "modified", 12, 1],
    ["src/demo/kit/backend.ts", "added", 74, 0],
    ["src/demo/tauri.demo.ts", "added", 18, 0],
  ].map(([path, status, additions, deletions]) => ({
    path,
    old_path: null,
    status,
    additions,
    deletions,
    binary: false,
    staged: false,
    conflicted: false,
  })),
};

/** What `preview_read` answers for the files the pane editor opens, by path below the repository. */
export const FILE_TEXTS: Record<string, string> = {
  "src/demo/kit/backend.ts": [
    "/** Answers the commands of the app without Tauri. */",
    "export class DemoBackend {",
    "  private readonly answers = new Map<string, Answer>();",
    "",
    "  /** Commands that always answer with the same value. */",
    "  fixed(values: Record<string, unknown>): void {",
    "    for (const [command, value] of Object.entries(values)) {",
    "      this.answers.set(command, () => value);",
    "    }",
    "  }",
    "",
    "  /** A command without an answer fails with its name. */",
    "  invoke(command: string, args?: Args): unknown {",
    "    const answer = this.answers.get(command);",
    "    if (!answer) throw new Error(`no demo answer for ${command}`);",
    "    return answer(args, this);",
    "  }",
    "}",
    "",
  ].join("\n"),
  "angular.json":
    '{\n  "serve": {\n    "configurations": {\n      "demo": { "port": 1422 }\n    }\n  }\n}\n',
};

/** What `fs_list` answers for the tree of the space panel, by directory. */
export const FILES: Record<string, { name: string; kind: "dir" | "file"; ignored: boolean }[]> = {
  "": [
    { name: "src", kind: "dir", ignored: false },
    { name: "node_modules", kind: "dir", ignored: true },
    { name: "angular.json", kind: "file", ignored: false },
    { name: "package.json", kind: "file", ignored: false },
    { name: "README.md", kind: "file", ignored: false },
  ],
  src: [
    { name: "demo", kind: "dir", ignored: false },
    { name: "main.ts", kind: "file", ignored: false },
  ],
  "src/demo": [
    { name: "kit", kind: "dir", ignored: false },
    { name: "tauri.demo.ts", kind: "file", ignored: false },
  ],
  "src/demo/kit": [
    { name: "backend.ts", kind: "file", ignored: false },
    { name: "bridge.ts", kind: "file", ignored: false },
  ],
};

export const CHANGED_FILE = {
  state: "text",
  old: '{\n  "serve": {\n    "configurations": {}\n  }\n}\n',
  new: '{\n  "serve": {\n    "configurations": {\n      "demo": { "port": 1422 }\n    }\n  }\n}\n',
};

/** The conversation of the demo's agents, for the chat tab (#1845). */
export const MAIN_ENTRIES = [
  {
    uuid: "m1",
    role: "user",
    blocks: [{ type: "text", text: "Why does the reconnect test fail on CI?" }],
  },
  {
    uuid: "m2",
    role: "assistant",
    blocks: [
      { type: "thinking", text: "Look at the test first." },
      { type: "tool_use", id: "tu1", name: "Bash", input: '{"command":"pnpm test reconnect"}' },
    ],
  },
  {
    uuid: "m3",
    role: "user",
    blocks: [{ type: "tool_result", tool_use_id: "tu1", text: "1 failed", is_error: true }],
  },
  {
    uuid: "m4",
    role: "assistant",
    blocks: [
      {
        type: "text",
        text: "The test waits a **fixed time**. It should wait for the `connected` event.",
      },
    ],
  },
];

/** The main agent's calls of terminal `t1`, by tool use id: the skills and the subagent it started. */
export const MAIN_CALLS = [
  {
    tool_use_id: "c1",
    name: "Skill",
    target: "github-issue",
    detail: "1109",
    started: new Date(ago(11)).toISOString(),
    ended: new Date(ago(10)).toISOString(),
    is_error: false,
    context: 18_000,
  },
  {
    tool_use_id: "c2",
    name: "Skill",
    target: "implementation",
    detail: "",
    started: new Date(ago(9)).toISOString(),
    ended: null,
    is_error: false,
    context: 42_000,
  },
];

export const TOKENS: Record<
  string,
  { input: number; output: number; cache_read: number; cache_creation: number }
> = {
  t1: { input: 84_200, output: 12_900, cache_read: 1_204_000, cache_creation: 96_400 },
  t7: { input: 21_300, output: 3_100, cache_read: 310_000, cache_creation: 28_800 },
};

/** The answer of `scripts_safe_outputs_preview`: a local gh-aw run with one item per output (#2111). */
export const SAFE_OUTPUTS = {
  run: "1765900000000-issue-triage-4242-0",
  workflow: `${HOME}/code/poimen/.github/workflows/issue-triage.md`,
  repository: "GravionLabs/poimen",
  number: 2111,
  notice: "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows",
  unsupported: ["update-issue"],
  items: [
    {
      id: 1,
      kind: "add_labels",
      repository: "GravionLabs/poimen",
      number: 2111,
      labels: ["area:scripts", "pbi"],
      refused: null,
    },
    {
      id: 2,
      kind: "add_comment",
      repository: "GravionLabs/poimen",
      number: 2111,
      body: "Labelled as a scripts PBI: the preview and the apply of safe outputs.",
      refused: null,
    },
    {
      id: 3,
      kind: "create_pull_request",
      repository: "GravionLabs/poimen",
      title: "[ai] Document the safe-output preview",
      body: "Adds a note on the preview.",
      branch: "docs/safe-outputs",
      diff: "diff --git a/docs/agents/frontend/agent-scripts.md b/docs/agents/frontend/agent-scripts.md\n--- a/docs/agents/frontend/agent-scripts.md\n+++ b/docs/agents/frontend/agent-scripts.md\n@@ -1,3 +1,4 @@\n # Agent scripts\n+\n+Safe outputs are previewed before they are applied.\n",
      refused: null,
    },
  ],
};
