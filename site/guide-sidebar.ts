/** The sidebar of the guide; `tests/guide.test.ts` fails when a page is missing from it. */
export const guideSidebar = [
  {
    text: "Start",
    items: [
      { text: "The poimen window", link: "/guide/" },
      { text: "Installation", link: "/guide/installation" },
      { text: "Getting started", link: "/guide/getting-started" },
    ],
  },
  {
    text: "Spaces and terminals",
    items: [
      { text: "Spaces and layouts", link: "/guide/spaces" },
      { text: "Terminals", link: "/guide/terminals" },
      { text: "Files and editor", link: "/guide/files" },
      { text: "Changes and review", link: "/guide/changes" },
      { text: "Space board", link: "/guide/board" },
    ],
  },
  {
    text: "Agents",
    items: [
      { text: "Agents", link: "/guide/agents" },
      { text: "Agent board and chat", link: "/guide/agent-board" },
      { text: "Accounts and limits", link: "/guide/accounts-and-limits" },
      { text: "Agent scripts and bots", link: "/guide/scripts" },
      { text: "MCP server", link: "/guide/mcp" },
    ],
  },
  {
    text: "GitHub and runs",
    items: [
      { text: "GitHub and tasks", link: "/guide/github" },
      { text: "Task spaces over several repositories", link: "/guide/multi-repo" },
      { text: "Runs", link: "/guide/runs" },
      { text: "Objective runs", link: "/guide/objective-runs" },
    ],
  },
  {
    text: "Elsewhere",
    items: [
      { text: "Remote machines", link: "/guide/remote-machines" },
      { text: "Console (TUI and CLI)", link: "/guide/console" },
    ],
  },
  {
    text: "Reference",
    items: [
      { text: "Keyboard shortcuts", link: "/guide/shortcuts" },
      { text: "Settings", link: "/guide/settings" },
      { text: "The project file", link: "/guide/project-file" },
      { text: "Questions and answers", link: "/guide/faq" },
    ],
  },
];
