// __MARKER__: written by `poimen-server integration install opencode`.
// Reinstalling overwrites this file and uninstalling removes it; put your own plugins beside it.
// It forwards opencode's session events to `poimen-server hook opencode`, which reports the
// agent status of the poimen terminal it runs in. Outside a poimen terminal it does nothing.

import { spawn, spawnSync } from "node:child_process";

const EXE = __EXE__;
const ARGS = ["hook", "opencode"];

// The events poimen maps (`opencode.rs` `map_hook`); every other one stays here.
const FORWARDED = new Set([
  "session.status",
  "session.idle",
  "session.error",
  "session.compacted",
  "permission.asked",
  "permission.replied",
  "question.asked",
  "question.replied",
  "question.rejected",
]);

// A subagent's session is a child of the one in the terminal: its events report for the root.
const parents = new Map();
// The assistant messages being written. Only a message seen before it completed is reported: a fork
// of a session copies completed messages, with their cost, under new ids.
const open = new Set();
let chain = Promise.resolve();

function root(id) {
  const seen = new Set();
  while (parents.has(id) && !seen.has(id)) {
    seen.add(id);
    id = parents.get(id);
  }
  return id;
}

// One hook at a time, so the reports reach the server in the order of the events.
function send(payload) {
  const line = JSON.stringify(payload);
  chain = chain.then(
    () =>
      new Promise((resolve) => {
        let child;
        try {
          child = spawn(EXE, ARGS, { stdio: ["pipe", "ignore", "ignore"], windowsHide: true });
        } catch {
          resolve();
          return;
        }
        child.on("error", () => resolve());
        child.on("exit", () => resolve());
        child.stdin.on("error", () => {});
        child.stdin.end(line);
      }),
  );
}

function text(value) {
  return typeof value === "string" && value ? value : undefined;
}

function payload(type, properties) {
  const p = properties ?? {};
  const own = text(p.sessionID) ?? text(p.info?.id);
  const status = p.status;
  const question = Array.isArray(p.questions) ? p.questions[0] : undefined;
  return {
    event: type,
    session_id: own ? root(own) : undefined,
    child: own ? parents.has(own) : false,
    status: text(typeof status === "string" ? status : status?.type),
    permission: text(p.permission),
    patterns: Array.isArray(p.patterns) ? p.patterns.filter((x) => typeof x === "string") : undefined,
    question: text(question?.question) ?? text(question?.header),
    error: text(p.error?.name),
  };
}

// The cost of an assistant message, once it is completed (`opencode.rs` `spend`).
function spend(info) {
  const id = text(info?.id);
  if (!id || info.role !== "assistant") return;
  const completed = info.time?.completed;
  if (!Number.isFinite(completed)) {
    open.add(id);
    return;
  }
  if (!open.delete(id)) return;
  const provider = text(info.providerID);
  if (!provider || !Number.isFinite(info.cost) || info.cost < 0) return;
  send({
    event: "message.completed",
    message_id: id,
    provider,
    cost: info.cost,
    completed_at: Math.trunc(completed),
  });
}

// A shared server (`serve`, `web`) or a TUI attached to one is not the terminal's agent.
function ownsTerminal() {
  const args = process.argv.slice(2);
  if (["serve", "web", "attach"].includes(args[0])) return false;
  return !args.some((a) => a === "--attach" || a.startsWith("--attach="));
}

export const PoimenAgentState = async () => {
  if (!process.env.POIMEN_TERMINAL_ID || !ownsTerminal()) return {};
  send({ event: "poimen.start" });
  process.once("exit", () => {
    try {
      spawnSync(EXE, ARGS, {
        input: JSON.stringify({ event: "poimen.exit" }),
        stdio: ["pipe", "ignore", "ignore"],
        timeout: 1500,
        windowsHide: true,
      });
    } catch {}
  });
  return {
    "chat.message": async (input) => {
      const id = text(input?.sessionID);
      if (id && parents.has(id)) return;
      send({ event: "chat.message", session_id: id });
    },
    event: async ({ event }) => {
      const type = event?.type;
      const info = event?.properties?.info;
      if (text(info?.id) && text(info?.parentID)) parents.set(info.id, info.parentID);
      if (type === "message.updated") spend(info);
      if (FORWARDED.has(type)) send(payload(type, event.properties));
    },
  };
};
