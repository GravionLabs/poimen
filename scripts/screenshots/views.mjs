// The views of the guide screenshots (#1109): what the app does before each picture. `scripts/screenshots.mjs`
// runs them in light and dark against the demo backend (`src/demo/poimen/`). A step uses what a user
// sees (a button name, a text), so a renamed label fails the run instead of shooting the wrong screen.

/** The instant the clock is fixed to; the demo data counts back from it (`src/demo/poimen/data.ts`). */
export const TIME = "2026-11-21T10:00:00Z";
/** The window of every picture. */
export const VIEWPORT = { width: 1280, height: 800 };

/** Saved UI state (`poimen.ui-state`) every view starts from: a wider sidebar. */
const BASE_UI = { sidebarWidth: 340, defaultsSeeded: true };

export const button = (page, name) => page.getByRole("button", { name, exact: true }).first();

/** Waits for the app to show the spaces. */
export async function ready(page) {
  await page.getByText("billing-api").first().waitFor();
}

/** Opens the pane row `name` of the sidebar (a double click pins the tab). */
export async function openPane(page, name, nth = 0) {
  await page.getByText(name, { exact: true }).nth(nth).dblclick();
}

/** Waits until the demo backend pushed the screens of the terminals `ids` (a canvas has no text to look for). */
export async function terminalShows(page, ...ids) {
  await page.waitForFunction(
    (want) =>
      want.every((id) => (document.body.dataset.demoTerminals ?? "").split(" ").includes(id)),
    ids,
  );
}

/** Opens the command palette from an open pane: a focused terminal keeps the keys for itself. */
export async function openPalette(page) {
  await page.getByText("Spaces", { exact: true }).first().click();
  await page.keyboard.press("ControlOrMeta+Shift+P");
}

/** The sidebar may have revealed the open pane by then or not yet: shoot it from the top. */
async function scrollSidebarUp(page) {
  await page.evaluate(
    () =>
      new Promise((done) =>
        requestAnimationFrame(() =>
          requestAnimationFrame(() => {
            for (const el of document.querySelectorAll("app-sidebar, app-sidebar *"))
              el.scrollTop = 0;
            done();
          }),
        ),
      ),
  );
}

/**
 * Each view: `name` (the file is `<name>-<theme>.png`), `ui` (more saved UI state), `run(page)` and the
 * guide page that shows it.
 */
export const VIEWS = [
  {
    // The tour of the window (`site/guide/index.md`): a pane, the space panel and the bottom panel.
    name: "window",
    ui: {
      spacePanel: { open: true, width: 260 },
      panelOpen: true,
      panelTab: "output",
      panelHeight: 220,
    },
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await page.locator("app-space-panel").getByText("angular.json").first().waitFor();
    },
  },
  {
    name: "sidebar",
    run: async (page) => {
      await ready(page);
    },
  },
  {
    name: "tabs",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
    },
  },
  {
    name: "blocked",
    run: async (page) => {
      await ready(page);
      await page
        .getByRole("treeitem", { name: /waiting: permission/ })
        .last()
        .dblclick();
      await terminalShows(page, "t4");
    },
  },
  {
    name: "runs",
    run: async (page) => {
      await ready(page);
      await button(page, "Runs").click();
      await page.getByText("Writing the demo backend").first().waitFor();
    },
  },
  {
    name: "flow",
    ui: { panelOpen: true, panelTab: "flow", panelHeight: 340 },
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await page.locator("app-flow-view, .flow").first().waitFor();
    },
  },
  {
    name: "palette",
    run: async (page) => {
      await ready(page);
      await page.keyboard.press("ControlOrMeta+Shift+P");
      await page.getByText("Close Tab").first().waitFor();
    },
  },
  {
    name: "jump",
    run: async (page) => {
      await ready(page);
      await page.keyboard.press("ControlOrMeta+K");
      await page.getByText("Needs you").first().waitFor();
    },
  },
  {
    name: "agent-picker",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await openPalette(page);
      await page.getByRole("tab", { name: "Skills" }).click();
      await page.getByText("Skill: deliver").first().click();
      await page.getByRole("dialog", { name: "Choose an agent" }).waitFor();
    },
  },
  {
    name: "terminal-search",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await page.keyboard.press("ControlOrMeta+Shift+F");
      await page
        .getByRole("textbox", { name: /search|find/i })
        .first()
        .fill("demo");
      await page.getByText("1 of 2").waitFor();
    },
  },
  {
    name: "changes",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await openPalette(page);
      await page.keyboard.type("Show Changes");
      await page.getByText("Show Changes").first().click();
      await page.locator(".cm-content").getByText("configurations").first().waitFor();
      await scrollSidebarUp(page);
    },
  },
  {
    name: "changes-comments",
    ui: {
      lineComments: {
        "/Users/demo/code/poimen": {
          pending: [
            {
              id: "c-demo-1",
              path: "angular.json",
              side: "new",
              start: 4,
              end: 4,
              quote: '      "demo": { "port": 1422 }',
              text: "Read the port from the environment, 1422 clashes with the dev server.",
            },
          ],
          sent: [],
        },
      },
    },
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await openPalette(page);
      await page.keyboard.type("Show Changes");
      await page.getByText("Show Changes").first().click();
      await page.locator(".cm-content").getByText("configurations").first().waitFor();
      await page
        .getByRole("list", { name: "Pending comments" })
        .getByText("Read the port")
        .waitFor();
      await scrollSidebarUp(page);
    },
  },
  {
    name: "board",
    run: async (page) => {
      await ready(page);
      await openPalette(page);
      await page.keyboard.type("Open Space Board");
      await page.getByText("Open Space Board").first().click();
      await page.getByRole("heading", { name: "In progress" }).waitFor();
      await page.getByRole("group", { name: /^Space poimen, in / }).waitFor();
      await scrollSidebarUp(page);
    },
  },
  {
    name: "terminal-ports",
    run: async (page) => {
      await ready(page);
      await page.getByRole("group", { name: "Listening ports" }).first().waitFor();
      await page.getByText(":4200", { exact: true }).first().waitFor();
    },
  },
  {
    name: "agent-board",
    run: async (page) => {
      await ready(page);
      await openPalette(page);
      await page.keyboard.type("Open Agents");
      await page.getByText("Open Agents").first().click();
      await page.getByRole("heading", { name: "Needs you" }).waitFor();
      await page
        .getByText(/cargo test -p billing/)
        .first()
        .waitFor();
      await scrollSidebarUp(page);
    },
  },
  {
    name: "chat-tab",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      // The menu of the editor tab, not of the sidebar row.
      await page
        .getByRole("tab", { name: /claude/ })
        .first()
        .click({ button: "right" });
      await page.getByRole("menuitem", { name: "Open as chat" }).click();
      await page
        .getByRole("region", { name: "Conversation" })
        .getByText("Why does the reconnect test fail on CI?")
        .waitFor();
      await scrollSidebarUp(page);
    },
  },
  {
    name: "space-panel",
    ui: { spacePanel: { open: true, width: 300 } },
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await page.locator("app-space-panel").getByText("angular.json").first().waitFor();
    },
  },
  {
    name: "pane-editor",
    ui: {
      paneEditors: {
        t1: {
          root: "/Users/demo/code/poimen",
          files: [
            { path: "angular.json", pinned: true },
            { path: "src/demo/kit/backend.ts", pinned: true },
          ],
          active: "src/demo/kit/backend.ts",
          expanded: ["src", "src/demo", "src/demo/kit"],
          treeWidth: 220,
          scroll: {},
        },
      },
    },
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await page.getByText("claude", { exact: true }).first().click({ button: "right" });
      await page.getByRole("menuitem", { name: "Open editor" }).click();
      await page.locator("app-pane-editor .cm-content").getByText("DemoBackend").first().waitFor();
      await scrollSidebarUp(page);
    },
  },
  {
    name: "scripts",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await button(page, "Scripts").click();
      await page.getByText("release-notes").first().waitFor();
    },
  },
  {
    name: "agentic-workflows",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await button(page, "Scripts").click();
      await page.getByText("issue-triage").first().waitFor();
    },
  },
  {
    name: "github",
    run: async (page) => {
      await ready(page);
      await button(page, "GitHub").click();
      await page.getByRole("button", { name: /^Issues/ }).click();
      await page.getByText("tooltip delay").first().waitFor();
    },
  },
  {
    name: "settings-server",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Server", { exact: true }).first().click();
      await page.getByText("Restart server…").waitFor();
    },
  },
  {
    name: "settings-sandbox",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Setup", { exact: true }).first().click();
      await page.getByText("sandbox-bwrap").waitFor();
    },
  },
  {
    name: "machines",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Machines", { exact: true }).first().click();
      await page.getByText("build-box").first().waitFor();
    },
  },
  {
    name: "settings-phones",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Phones", { exact: true }).first().click();
      await page.getByText("Pixel 9").first().waitFor();
    },
  },
  {
    name: "settings-github-hosts",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Agents", { exact: true }).first().click();
      await page.waitForFunction(
        () => document.querySelector("input.github-hosts")?.value === "ghe.example.com",
      );
      await page
        .getByLabel("GitHub hosts")
        .evaluate((el) => el.scrollIntoView({ block: "center" }));
    },
  },
  {
    name: "settings-transfer",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Export & import", { exact: true }).first().click();
      await page.getByRole("button", { name: "Import settings…" }).waitFor();
    },
  },
  {
    name: "schemas",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Color scheme").first().waitFor();
    },
  },
  {
    name: "settings-keyboard",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Keyboard", { exact: true }).first().click();
      await page.getByRole("button", { name: "Record Command Palette" }).waitFor();
    },
  },
  {
    name: "settings-accounts",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Accounts", { exact: true }).first().click();
      await page.getByText("~/.claude-work").first().waitFor();
      await button(page, "Add account").click();
      await page.locator('input[name="account-name"]').fill("personal");
      await page.getByRole("button", { name: "Add and log in" }).waitFor();
    },
  },
  {
    name: "setup",
    ui: { onboarding: { lastStep: "tools" } },
    run: async (page) => {
      await ready(page);
      await page.getByRole("dialog", { name: "Set up poimen" }).waitFor();
      await page.getByRole("list", { name: "Tools" }).getByText("GitHub CLI (gh)").waitFor();
      await button(page, "Check again").waitFor();
    },
  },
  {
    name: "run-events",
    ui: { panelOpen: true, panelTab: "events", panelHeight: 340 },
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await page.getByText("attention.raised").first().waitFor();
    },
  },
  {
    name: "takeover",
    run: async (page) => {
      await ready(page);
      // The second "shell" row: the shell of the space infra (t6); the first is poimen's.
      await openPane(page, "shell", 1);
      await terminalShows(page, "t6");
      await button(page, "Take over").waitFor();
    },
  },
  {
    name: "agent-confirm-dialog",
    run: async (page) => {
      await ready(page);
      await openPane(page, "claude");
      await terminalShows(page, "t1", "t2");
      await page.evaluate(() =>
        window.__demo.emit("backend", {
          kind: "agent.confirm_requested",
          data: {
            id: "confirm-1",
            caller_terminal_id: "t1",
            caller_name: "claude",
            action: "start_agent",
            space_name: "billing-api",
            text: "Fix the rounding of partial refunds, see #412. Run cargo test -p billing before you finish.",
          },
        }),
      );
      await page.getByRole("button", { name: "Allow once" }).waitFor();
    },
  },
  {
    name: "multi-repo-task",
    run: async (page) => {
      await ready(page);
      await openPalette(page);
      await page.keyboard.type("Start multi-repo task");
      await page.getByText("Start multi-repo task…").first().click();
      const dialog = page.getByRole("dialog", { name: "Start multi-repo task" });
      await dialog.waitFor();
      await dialog.locator('input[name="task-branch"]').fill("feat/1234-login");
      for (const repo of ["acme/billing-api", "acme/web-client"]) {
        await dialog.locator('input[name="task-entry"]').fill(repo);
        await dialog.getByRole("button", { name: "Add", exact: true }).click();
      }
      await dialog.getByRole("textbox", { name: "Base of acme/billing-api" }).fill("release/next");
    },
  },
  {
    name: "repo-groups",
    run: async (page) => {
      await ready(page);
      await button(page, "Settings").click();
      await page.getByText("Repository groups", { exact: true }).first().click();
      await page.getByRole("button", { name: "Start multi-repo task for checkout" }).waitFor();
    },
  },
  {
    name: "trust-prompt",
    run: async (page) => {
      await ready(page);
      await page.evaluate((home) => {
        window.__demo.set("create_space", {
          created: false,
          space_id: "",
          trust: {
            root: `${home}/code/checkout`,
            files: [".poimen/config.json"],
            hash: "demo",
            commands: [
              { what: 'layout: pane "agent"', command: "claude" },
              { what: "setup", command: "pnpm install" },
              { what: "teardown", command: "docker compose down" },
              { what: 'command "test"', command: "pnpm test" },
            ],
          },
        });
      }, "/Users/demo");
      await openPalette(page);
      await page.keyboard.type("New Space");
      await page.getByText("New Space…").first().click();
      const dialog = page.getByRole("dialog", { name: "New space" });
      await dialog.locator("input").first().fill("/Users/demo/code/checkout");
      await dialog.getByRole("button", { name: "Create", exact: true }).click();
      await page.getByRole("button", { name: "Trust and run" }).waitFor();
    },
  },
  {
    // No space on this computer or a machine: the start page (`site/guide/getting-started.md`).
    name: "start-page",
    run: async (page) => {
      await page.addInitScript(() => {
        window.__demoOverrides = {
          snapshot: { spaces: [], tabs: [], terminals: [] },
          list_machines: [],
        };
      });
      await page.reload();
      await page.getByRole("heading", { name: "No spaces yet" }).waitFor();
    },
  },
  {
    // The Configuration section of a space with a project file (`site/guide/project-file.md`).
    name: "space-config",
    run: async (page) => {
      await ready(page);
      const text = JSON.stringify(
        {
          layout: {
            panes: [
              { name: "agent", command: "claude" },
              { name: "tests", split: { from: "agent", direction: "right", ratio: 0.6 } },
            ],
          },
          setup: "pnpm install",
          teardown: "docker compose down",
        },
        null,
        2,
      );
      await page.evaluate((file) => window.__demo.set("project_file", file), {
        root: "/Users/demo/code/poimen",
        exists: true,
        text,
      });
      await page.locator("header.head").first().click({ button: "right" });
      await page.getByRole("menuitem", { name: "Configure space..." }).click();
      await page.getByText("Configuration", { exact: true }).first().waitFor();
      await page.locator("#config").scrollIntoViewIfNeeded();
      await scrollSidebarUp(page);
    },
  },
];

export const baseUi = (view) => JSON.stringify({ ...BASE_UI, ...(view.ui ?? {}) });
