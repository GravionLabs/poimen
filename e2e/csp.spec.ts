// The content security policy of the desktop app (#2305): the demo app runs under the policy of
// `src-tauri/tauri.conf.json`, and no main view may violate it. The demo build has no Tauri, so the
// test serves the policy as the document's header; the built app is checked by hand.
import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { terminalShows } from "../scripts/screenshots/views.mjs";
import { button, openDemo, openPane, ready } from "./support";

const csp = (
  JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")) as {
    app: { security: { csp: Record<string, string> } };
  }
).app.security.csp;

/** The policy as a header, plus the socket of the dev server's reload. */
const POLICY = Object.entries({ ...csp, "connect-src": `${csp["connect-src"]} ws:` })
  .map(([directive, sources]) => `${directive} ${sources}`)
  .join("; ");

const ROOT = "/Users/demo/code/poimen";
const REMOTE = "https://images.example.com/pixel.png?d=secret";
const NOTES = `# Notes

![a pixel](${REMOTE})

\`\`\`mermaid
graph TD
  A[Start] --> B[End]
\`\`\`
`;

/** Answers the demo has none for, or that need a remote image. */
const OVERRIDES = {
  preview_read: { state: "text", text: NOTES, size: NOTES.length, hash: "h1" },
  github_issue_detail: {
    number: 1,
    title: "An issue",
    url: "https://github.com/acme/poimen/issues/1",
    body: `![a pixel](${REMOTE})`,
    state: "OPEN",
    stateReason: null,
    author: "jk",
    labels: [],
    assignees: [],
    milestone: null,
    parent: null,
    subIssues: [],
    pullRequests: [],
    viewerCanUpdate: false,
    assignableUsers: [],
  },
};

/** Opens the demo under the policy and returns what it reports and requests. */
async function openUnderPolicy(page: Page, state?: object) {
  const violations: string[] = [];
  const remote: string[] = [];
  await page.exposeFunction("cspViolation", (text: string) => violations.push(text));
  await page.addInitScript((overrides) => {
    document.addEventListener("securitypolicyviolation", (event) => {
      void (window as unknown as { cspViolation(text: string): void }).cspViolation(
        `${event.violatedDirective}: ${event.blockedURI}`,
      );
    });
    (window as unknown as { __demoOverrides: unknown }).__demoOverrides = overrides;
  }, OVERRIDES);
  page.on("request", (request) => {
    if (new URL(request.url()).hostname === new URL(REMOTE).hostname) remote.push(request.url());
  });
  await page.route(
    (url) => url.pathname === "/",
    async (route) => {
      const response = await route.fetch();
      await route.fulfill({
        response,
        headers: { ...response.headers(), "content-security-policy": POLICY },
      });
    },
  );
  await openDemo(page, state);
  await ready(page);
  return { violations, remote };
}

test("the policy is in force", async ({ page }) => {
  const { violations } = await openUnderPolicy(page);

  await page.evaluate((url) => void (new Image().src = url), REMOTE);

  await expect.poll(() => violations).toEqual([`img-src: ${REMOTE}`]);
});

test("the terminal, the chat tab and the pane editor run under the policy", async ({ page }) => {
  const { violations, remote } = await openUnderPolicy(page);

  await openPane(page, "claude");
  await terminalShows(page, "t1", "t2");
  await expect(page.locator("app-terminal-view canvas").first()).toBeAttached();

  await page
    .getByRole("tab", { name: /claude/ })
    .first()
    .click({ button: "right" });
  await page.getByRole("menuitem", { name: "Open as chat" }).click();
  const chat = page.getByRole("region", { name: "Conversation" });
  await expect(chat.getByText("Why does the reconnect test fail on CI?")).toBeVisible();
  await page.evaluate((image) => {
    const demo = window as unknown as {
      __demo: { emit(event: string, payload: unknown): void };
      __demoCalls: { command: string; args?: Record<string, unknown> }[];
    };
    const watch = demo.__demoCalls.findLast(
      (c) => c.command === "subagents_watch" && c.args?.["mainEntries"],
    );
    demo.__demo.emit("subagents", {
      key: watch?.args?.["key"],
      session: "demo-session-1",
      update: {
        kind: "main_entries",
        fresh: true,
        truncated: false,
        entries: [{ uuid: "a1", role: "assistant", blocks: [{ type: "text", text: image }] }],
      },
    });
  }, `![a pixel](${REMOTE})`);
  await expect(chat.locator(".remote-image")).toContainText("a pixel");

  await page.getByText("claude", { exact: true }).first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Open editor" }).click();
  await expect(page.locator("app-pane-editor")).toBeVisible();

  expect(violations).toEqual([]);
  expect(remote).toEqual([]);
});

test("a Markdown file with a diagram and its source run under the policy", async ({ page }) => {
  const tab = `preview:${ROOT}/docs/notes.md`;
  const { violations, remote } = await openUnderPolicy(page, {
    editor: {
      groups: [{ id: 1, tabs: [{ paneId: tab, pinned: true }], activeId: tab }],
      layout: { kind: "group", id: 1 },
      focusedId: 1,
    },
  });
  const preview = page.locator("app-file-preview");

  await expect(preview.locator(".mermaid-diagram svg")).toBeVisible();
  await expect(preview.locator(".remote-image a")).toHaveText(REMOTE);
  await preview.getByRole("button", { name: "Source" }).click();
  await expect(preview.locator(".cm-content")).toContainText("# Notes");

  expect(violations).toEqual([]);
  expect(remote).toEqual([]);
});

test("an issue's detail runs under the policy", async ({ page }) => {
  const { violations, remote } = await openUnderPolicy(page);

  await button(page, "GitHub").click();
  await page.getByRole("button", { name: /^Issues/ }).click();
  await page.getByText("tooltip delay").first().click();
  await expect(page.getByTestId("detail-body").locator(".remote-image a")).toHaveText(REMOTE);

  expect(violations).toEqual([]);
  expect(remote).toEqual([]);
});
