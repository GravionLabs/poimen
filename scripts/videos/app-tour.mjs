// The steps of the app tour (#2012), like the views of `scripts/screenshots/views.mjs`: what the tour does and
// how long each step stays on screen. `scripts/videos.mjs` plays them on the demo backend and records them.
// Agents change status through the event the server sends (`terminal.agent_status_changed`), and the demo
// snapshot is changed with it, because the app re-reads the snapshot right after the event.
import { openPalette, openPane, ready, terminalShows } from "../screenshots/views.mjs";

/**
 * Sets the agent status of terminal `id` the way the server would: the next snapshot has it (with its tab and
 * space) and the event tells the app. `extra` holds `agent_message`, `agent_kind`, `agent_title`.
 */
export async function setStatus(page, id, status, extra = {}) {
  await page.evaluate(
    async ({ id, status, extra }) => {
      const demo = window.__demo;
      const snap = await demo.invoke("snapshot");
      const terminal = snap.terminals.find((t) => t.terminal_id === id);
      for (const key of ["agent_message", "agent_message_at", "agent_kind", "agent_title"])
        delete terminal[key];
      delete terminal.agent_progress;
      Object.assign(terminal, extra, { agent_status: status, agent_status_since: Date.now() });
      if (extra.agent_message) terminal.agent_message_at = Date.now();
      // A tab and a space show their most urgent terminal, as the server aggregates them.
      const URGENCY = ["blocked", "error", "working", "done", "idle", "unknown"];
      const urgent = (list) =>
        list.map((t) => t.agent_status).sort((a, b) => URGENCY.indexOf(a) - URGENCY.indexOf(b))[0];
      const tab = snap.tabs.find((t) => t.tab_id === terminal.tab_id);
      tab.agent_status = urgent(snap.terminals.filter((t) => t.tab_id === tab.tab_id));
      const space = snap.spaces.find((s) => s.space_id === terminal.space_id);
      space.agent_status = urgent(snap.terminals.filter((t) => t.space_id === space.space_id));
      demo.set("snapshot", snap);
      demo.emit("backend", {
        kind: "terminal.agent_status_changed",
        data: { terminal_id: id, agent_status: status, ...extra },
      });
    },
    { id, status, extra },
  );
}

/** Each step: `name` (for an error), `run(page)` and `hold`, the milliseconds it stays on screen after. */
export const TOUR = [
  {
    name: "spaces",
    run: (page) => ready(page),
    hold: 2500,
  },
  {
    name: "open the agent",
    run: async (page) => {
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
    },
    hold: 2500,
  },
  {
    name: "a reviewer starts working",
    run: (page) => setStatus(page, "t7", "working", { agent_title: "Review the demo backend" }),
    hold: 2000,
  },
  {
    name: "the agent is blocked",
    run: (page) =>
      setStatus(page, "t1", "blocked", {
        agent_kind: "permission",
        agent_message: "Allow `pnpm test`?",
      }),
    hold: 3000,
  },
  {
    name: "answer it",
    run: async (page) => {
      await page.locator(".xterm").first().click();
      await page.keyboard.press("Enter");
      await setStatus(page, "t1", "working", { agent_title: "Run the tests" });
    },
    hold: 2500,
  },
  {
    name: "the reviewer is done",
    run: (page) =>
      setStatus(page, "t7", "done", { agent_message: "Reviewed: 2 notes, no blocker" }),
    hold: 2000,
  },
  {
    // t1 stays working while its demo run (`Writing the demo backend`) runs, as in the app: the agent of
    // billing-api finishes instead.
    name: "another agent is done",
    run: (page) =>
      setStatus(page, "t4", "done", { agent_message: "Fixed the rounding of partial refunds" }),
    hold: 3000,
  },
  {
    name: "review the changes",
    run: async (page) => {
      await openPalette(page);
      await page.keyboard.type("Show Changes", { delay: 40 });
      await page.getByText("Show Changes").first().click();
      await page.locator(".cm-content").getByText("configurations").first().waitFor();
    },
    hold: 5000,
  },
];
