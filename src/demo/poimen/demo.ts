// The answers of the demo backend (#1109): the commands the screenshot views call, from `data.ts`.
// A command that is not answered here fails the run with its name (`kit/backend.ts`).
import { DEFAULT_SETTINGS } from "../../app/core/settings";
import { DemoBackend, type DemoChannel } from "../kit/backend";
import { GUIDE } from "./guide";
import { MACHINE_CHECK } from "./machine-check";
import {
  scriptFile,
  scriptList,
  CHANGED_FILE,
  CONTROLLED_ELSEWHERE,
  DETECTED,
  FILES,
  FILE_TEXTS,
  HARNESSES,
  MAIN_CALLS,
  MAIN_ENTRIES,
  MILESTONES,
  TOKENS,
  HOME,
  DEVICES,
  MACHINES,
  PAIR_OFFER,
  MACHINE_SNAPSHOT,
  RUN,
  REPOS,
  SAFE_OUTPUTS,
  SCREENS,
  SNAPSHOT,
} from "./data";
import { CLOUD_RUNS } from "./cloud-runs";
import { answerAgent } from "./agent-answer";
import { deliverPlan } from "./deliver-plan";
import { DemoChanges } from "./changes-state";
import { DemoIssues, type NewIssue } from "./issues-state";
import { DemoPulls } from "./pulls-state";
import { DemoTerminals } from "./terminals-state";
import type { IssueEdit } from "../../app/github/issue-model";
import type { PrAction, PrEdit } from "../../app/github/pulls";
import { ITEM_PREVIEW, ITEM_TARGET } from "./item";
import { LEADING_LABELS } from "./leading-labels";
import { RELEASE_NOTES } from "./release-notes";

const enc = new TextEncoder();

/** A string argument of a command; empty when it is missing. */
const text = (args: Record<string, unknown> | undefined, key: string): string => {
  const value = args?.[key];
  return typeof value === "string" ? value : "";
};
/** The blinking cursor would make two runs differ. */
const HIDE_CURSOR = "\x1b[?25l";

export function createPoimenDemo(): DemoBackend {
  const backend = new DemoBackend();
  let nextStream = 1;
  // What the writes of the demo keep (#2682).
  const changes = new DemoChanges();
  const pulls = new DemoPulls();
  const issues = new DemoIssues();
  const terminals = new DemoTerminals();
  backend.fixed({
    system_notify: true,
    app_version: "0.31.0",
    app_channel: "stable",
    app_updates: true,
    release_notes: RELEASE_NOTES,
    ensure_backend: { state: "running", reason: null },
    recover_server: { state: "ignored" },
    backend_info: { version: "0.31.0", protocol: 1, supported: 1 },
    get_settings: {
      ...DEFAULT_SETTINGS,
      githubHosts: ["ghe.example.com"],
      home: HOME,
      theme: "system",
      runners: [
        {
          name: "milestone-runner",
          command: ["milestone-runner"],
          targets: ["milestone", "issues"],
          watchArgs: ["--watch"],
          missingHint: null,
        },
      ],
      accounts: [{ agent: "claude", name: "work", dir: "~/.claude-work" }],
      repoGroups: [
        { name: "checkout", repos: ["acme/billing-api", "acme/web-client"] },
        { name: "platform", repos: ["acme/billing-api", "acme/infra"] },
      ],
      machines: MACHINES.map(({ name, ssh, reposDir }) => ({
        name,
        ssh,
        reposDir,
      })),
    },
    seed_space_defaults: null,
    repo_prefix: "",
    preview_watch: null,
    preview_unwatch: null,
    fs_watch: null,
    fs_unwatch: null,
    server_socket_path: `${HOME}/Library/Application Support/poimen/server.sock`,
    server_log_path: `${HOME}/.local/state/poimen/server.log`,
    get_harnesses: HARNESSES,
    // The Layouts page reads the built-in layout; the demo shows none.
    default_spaces_layout: null,
    list_agent_sessions: [],
    get_agent_actions: { actions: [] },
    github_leading_labels: LEADING_LABELS,
    github_label_icons: [],
    github_configured_icons: [],
    agent_grants: { grants: [] },
    get_worktree_rule: { mode: "unset", limit: 4, cross_space: false },
    remote_files_send: [],
    set_terminal_colors: null,
    set_system_notification: null,
    set_source_roots: null,
    account_add: { dir: `${HOME}/.claude-work` },
    account_login: null,
    account_remove: null,
    get_color_schemes: { schemes: [], warnings: [] },
    list_machines: MACHINES,
    get_relay_url: "wss://relay.example.com",
    set_relay_url: "wss://relay.example.com",
    device_list: { server_public_key: "c2VydmVyLWtleQ==", devices: DEVICES },
    device_pair_confirm: { device: null },
    // `device_revoke` answers nothing, as the command does.
    device_revoke: null,
    machine_snapshot: MACHINE_SNAPSHOT,
    ssh_config_hosts: [{ host: "build-box", configured: true }],
    subagents_unwatch: null,
    tokens_unwatch: null,
    github_pr_auto_merge: null,
    github_pr_disable_auto_merge: null,
    hooks_status: [
      { agent: "claude", state: "installed", mcp: "installed" },
      { agent: "claude", account: "work", state: "installed", mcp: null },
      { agent: "copilot", state: "installed", mcp: "installed" },
    ],
    skill_stubs_plan: [],
    list_dirs: [],
    resolve_space_template: null,
    repo_group_states: {
      "acme/billing-api": "cloned",
      "acme/web-client": "cloned",
      "acme/infra": "not-cloned",
    },
    machine_check: MACHINE_CHECK,
    sandbox_checks: [
      { id: "sandbox-srt", ok: true, detail: "version 0.0.83, installed by poimen" },
      { id: "sandbox-bwrap", ok: true, detail: "version 0.11.1" },
      { id: "sandbox-socat", ok: true, detail: "found on the login-shell PATH" },
      {
        id: "sandbox-rg",
        ok: false,
        detail: "not found on the login-shell PATH",
        fix: "sudo apt install ripgrep",
      },
      {
        id: "sandbox-userns",
        ok: false,
        detail: "not tested: fix the sandbox checks above first",
      },
    ],
    set_sandbox: null,
    set_workflow_sandbox: null,
    sandbox_sources: {
      uses: [
        { kind: "mode", name: "agent", profile: "worktree", source: "your config" },
        {
          kind: "script",
          name: "review",
          profile: "offline",
          source: `project script ${HOME}/code/poimen/.agents/scripts/review.md`,
        },
      ],
      workflows: [
        {
          root: `${HOME}/code/poimen`,
          path: ".github/workflows/issue-triage.md",
          profile: "worktree",
        },
      ],
    },
    sandbox_status: {
      state: "ready",
      version: "0.0.83",
      path: null,
      reason: null,
      outdated: false,
    },
    sandbox_setup: { state: "ready", version: "0.0.83", path: null, reason: null },
    machine_sandbox_status: { state: "ready", version: "0.0.83", path: null, reason: null },
    machine_sandbox_plan: null,
    machine_sandbox_run: null,
    machine_sandbox_cancel: null,
    local_check: MACHINE_CHECK,
    setup_agents: { agents: ["claude", "copilot"], seeded: false, layouts: {} },
    terminal_input: null,
    tab_focus: null,
    pane_mark_seen: null,
    pane_verify: { state: "none" },
    project_entries: { commands: [], presets: [], locked: false },
    clipboard_write_text: null,
    terminal_resize: null,
    close_terminal: null,
    schedules_list: { paused: false, schedules: [] },
    schedules_alerts: { alerts: [] },
    pr_watch_list: { watches: [] },
    pr_watch_set: { watches: [] },
    pr_watch_ack: null,
    changes_file: CHANGED_FILE,
    changes_findings: { state: "none" },
    changes_guide: GUIDE,
    changes_review_threads: { state: "none" },
    worktree_branches: [],
    item_link_parse: ITEM_TARGET,
    item_link_take: null,
    item_preview: ITEM_PREVIEW,
    pr_worktree: { path: `${HOME}/code/poimen`, branch: "feat/1109-demo-backend", created: false },
    // The worktree has a space already: it is only focused.
    create_space: { space_id: SNAPSHOT.spaces[0].space_id, created: false },
    azure_pulls: { viewer: null, repos: [] },
    azure_repo: null,
    azure_work_items: { projects: [] },
    scripts_watch: null,
    bots_home_dir: HOME,
    bots_create: {
      dir: `${HOME}/poimen-bots/build-watcher`,
      file: "build-watcher.md",
    },
    scripts_schedules_reconcile: null,
    scripts_unwatch: null,
  });
  const POIMEN = `${HOME}/code/poimen`;
  backend.answer({
    snapshot: () => terminals.snapshot(),
    terminal_create: (args) => terminals.create(args?.["spaceId"], args?.["cwd"]),
    changes_stage: (args) =>
      changes.stage(text(args, "dir"), args?.["paths"] as string[], args?.["stage"] === true),
    changes_commit: (args) => changes.commit(text(args, "dir"), text(args, "message")),
    changes_push: (args) => changes.push(text(args, "dir")),
    changes_create_pull_request: (args) =>
      pulls.create(
        text(args, "dir"),
        text(args, "base"),
        text(args, "title"),
        text(args, "body"),
        args?.["draft"] === true,
      ),
    // Nothing to offer until the demo pushed or has created a pull request.
    changes_pr_state: (args) => {
      const dir = text(args, "dir");
      const repo = REPOS[dir];
      const existing = changes.pushed(dir) ? pulls.existing(dir) : null;
      const known = repo && changes.pushed(dir);
      return {
        provider: "github",
        branch: known ? repo.branch : null,
        base: known ? "main" : null,
        pushed: !!known,
        existing,
        error: null,
      };
    },
    github_pull_detail: (args) => pulls.detail(args?.["root"], args?.["number"]),
    github_pr_action: (args) =>
      pulls.action(args?.["root"], args?.["number"], args?.["action"] as PrAction, args?.["body"]),
    github_pr_merge: (args) => pulls.merge(args?.["root"], args?.["number"]),
    github_pr_edit: (args) =>
      pulls.edit(args?.["root"], args?.["number"], args?.["edit"] as PrEdit),
    github_labels: () => ["bug", "pbi"],
    github_issue_edit: (args) => issues.edit(args?.["number"], args?.["edit"] as IssueEdit),
    github_issue_create: (args) => issues.create(args?.["issue"] as NewIssue),
    // The offer expires five minutes after it was asked for, as the server's does.
    device_pair_start: () => ({
      ...PAIR_OFFER,
      expires_at: Date.now() + 5 * 60_000,
    }),
    // The changed device itself, as the command answers it.
    device_set: (args) => ({
      ...(DEVICES.find((d) => d.id === args?.["id"]) ?? DEVICES[0]),
      allow_approvals: args?.["allowApprovals"] === true,
    }),
    limits_get: (args) => ({
      accounts: args?.["machine"]
        ? []
        : [
            {
              account: "default",
              readings: [
                {
                  window: "five_hour",
                  utilization: 0.38,
                  resetsAt: "2026-11-21T13:00:00Z",
                },
                {
                  window: "seven_day",
                  utilization: 0.21,
                  resetsAt: "2026-11-25T09:00:00Z",
                },
              ],
            },
          ],
    }),
    gh_aw_cloud_cancel: () => null,
    gh_aw_cloud_info: () => ({
      repo: "GravionLabs/poimen",
      trialRepo: "octocat/gh-aw-trial",
    }),
    gh_aw_cloud_result: () => null,
    gh_aw_cloud_run: () => ({ status: "started", url: null }),
    gh_aw_cloud_trial: () => ({ status: "extensionMissing" }),
    github_aw_runs: () => CLOUD_RUNS,
    set_deliver_enabled: () => null,
    deliver_plan: (args) => deliverPlan(args),
    agent_answer: answerAgent,
    agent_prompt_plan: () => [{ kind: "claude", args: ["demo prompt"] }],
    set_terminal_priority: () => null,
    limits_release: () => null,
    limits_start_gate: () => null,
    scripts_list: (args) => scriptList(args?.["dir"] === POIMEN),
    scripts_read: (args) => scriptFile(text(args, "file")),
    scripts_safe_outputs: () => [],
    scripts_safe_output_drop: () => null,
    scripts_safe_outputs_preview: () => SAFE_OUTPUTS,
    scripts_safe_output_apply: (args) => ({
      url: `https://github.com/GravionLabs/poimen/issues/2111#item-${String(args?.["item"])}`,
      note: null,
    }),
    changes_abort_operation: () => "",
    changes_continue_operation: () => "",
    changes_list: (args) => changes.list(text(args, "dir"), text(args, "scope")),
    detected_entries: (args) => (text(args, "dir") === POIMEN ? DETECTED : []),
    remote_source: () => ({ base: null, sha: null, path: null, text: null }),
    repo_root: (args) => text(args, "dir"),
    fs_list: (args) => FILES[text(args, "dir")] ?? [],
    fs_pane_root: () => POIMEN,
    // The space overview reads the project file of its space; the demo spaces have none yet.
    project_file: (args) => ({ root: text(args, "dir"), exists: false, text: "" }),
    preview_read: (args) => {
      const path = text(args, "path").replace(`${POIMEN}/`, "");
      const content = FILE_TEXTS[path] ?? '{\n  "name": "poimen"\n}\n';
      return {
        state: "text",
        text: content,
        size: content.length,
        hash: "demo",
      };
    },
    github_pulls: (args) => ({
      viewer: "demo",
      repos: ((args?.["dirs"] as string[] | undefined) ?? [])
        .filter((d) => d === POIMEN || pulls.has(d))
        .map((root) => ({
          root,
          repo: `acme/${root.split("/").pop()}`,
          status: "ok",
          pulls: pulls.rows(root),
        })),
    }),
    github_issue_detail: (args) => issues.detail(args?.["number"]),
    subagents_watch: (args, b) => {
      const id = text(args, "terminalId");
      const session = SNAPSHOT.terminals.find((t) => t.terminal_id === id)?.agent_session?.value;
      if (!session) return false;
      // The transcript reader answers with the main agent's calls once the watch started.
      setTimeout(() => {
        const update = {
          kind: "main",
          calls: MAIN_CALLS,
          tools: 14,
          usage: [],
        };
        b.emit("subagents", { key: args?.["key"], session, update });
        b.emit("subagents", {
          key: args?.["key"],
          session,
          update: { kind: "list", agents: [] },
        });
        if (args?.["mainEntries"]) {
          const update = {
            kind: "main_entries",
            entries: MAIN_ENTRIES,
            fresh: true,
            truncated: false,
          };
          b.emit("subagents", { key: args["key"], session, update });
        }
      }, 30);
      return true;
    },
    tokens_watch: (args, b) => {
      const id = text(args, "terminalId");
      const totals = TOKENS[id];
      if (totals) setTimeout(() => b.emit("tokens", { terminal_id: id, totals, samples: [] }), 30);
      return totals !== undefined;
    },
    github_milestones: (args) =>
      ((args?.["dirs"] as string[] | undefined) ?? [])
        .filter((d) => d === POIMEN)
        .map((root) => ({
          root,
          repo: "acme/poimen",
          status: "ok",
          milestones: MILESTONES,
        })),
    github_issues: (args) =>
      ((args?.["dirs"] as string[] | undefined) ?? [])
        .filter((d) => d === POIMEN)
        .map((root) => ({
          root,
          repo: "acme/poimen",
          status: "ok",
          issues: issues.list(!!args?.["closed"]),
          truncated: false,
          asOf: new Date(Date.now() - 3 * 60_000).toISOString(),
        })),
    github_repo: (args) => (args?.["dir"] === POIMEN ? { owner: "acme", name: "poimen" } : null),
    deliver_watch: (args, b) => {
      const dirs = (args?.["dirs"] as string[] | undefined) ?? [];
      const root = `${HOME}/code/poimen`;
      if (dirs.includes(root)) {
        setTimeout(() => b.emit("deliver", { root, read: { kind: "events", runs: [RUN] } }), 0);
      }
      return dirs.filter((d) => d === root);
    },
    deliver_run_command: () => "demo-command",
    sandbox_allow_host: () => null,
    repo_list: (args) => ({
      path: args?.["path"],
      provider: "github",
      url: "https://github.com/acme",
      dir: args?.["path"],
      truncated: false,
      repos: [
        {
          name: "poimen",
          folder: "poimen",
          cloned: true,
          cloned_path: POIMEN,
          archived: false,
        },
        {
          name: "site",
          folder: "site",
          cloned: false,
          archived: false,
          description: "Website",
        },
        { name: "legacy", folder: "legacy", cloned: false, archived: true },
      ],
    }),
    repo_clone: (args) => ({
      path: `${String(args?.["path"])}/${String(args?.["name"])}`,
      cloned: true,
    }),
    repo_info: (args) =>
      Object.fromEntries(
        ((args?.["dirs"] as string[] | undefined) ?? []).flatMap((dir) => {
          const repo = REPOS[dir];
          if (!repo) return [];
          const info = {
            branch: repo.branch,
            worktree: repo.worktree ?? false,
            ...changes.counts(dir),
            behind: repo.behind,
            on_base: repo.branch === "main",
            common_dir: `${dir}/.git`,
          };
          return [[dir, info]];
        }),
      ),
    branch_pulls: (args) =>
      Object.fromEntries(
        ((args?.["dirs"] as string[] | undefined) ?? []).flatMap((dir) => {
          const pull = pulls.branchPull(dir);
          return pull ? [[dir, pull]] : [];
        }),
      ),
    open_terminal: (args) => {
      const channel = args?.["onRecord"] as DemoChannel;
      const id = text(args, "target");
      const control = args?.["mode"] === "control";
      // The view knows the stream only once this answer arrived: push after it, as the server does.
      setTimeout(() => {
        // Another client (the console) holds the controller: the app reopens it read-only.
        if (control && CONTROLLED_ELSEWHERE.has(id)) {
          channel.send({
            type: "closed",
            reason: "the poimen console controls it",
            code: "controller_held",
          });
          return;
        }
        channel.send({ type: "reset", cols: 100, rows: 30 });
        if (control) channel.send({ type: "controller", attached: true });
        channel.send({
          type: "bytes",
          data: enc.encode((SCREENS[id] ?? []).join("\r\n") + HIDE_CURSOR),
        });
        // What the screenshot views wait for: a canvas has no text to look for.
        const shown = new Set(
          (document.body.dataset["demoTerminals"] ?? "").split(" ").filter(Boolean),
        );
        document.body.dataset["demoTerminals"] = [...shown.add(id)].join(" ");
      }, 50);
      return { id: nextStream++ };
    },
  });
  return backend;
}
