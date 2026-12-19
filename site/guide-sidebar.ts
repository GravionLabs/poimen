/** The sidebar of the guide; `tests/guide.test.ts` fails when a page is missing from it. */
export const guideSidebar = [
  {
    label: "Start",
    items: [
      { label: "The poimen window", link: "/guide/" },
      { label: "Installation", link: "/guide/installation" },
      {
        label: "Build for your organization",
        link: "/guide/organization-build",
        badge: { text: "Experimental", variant: "caution" },
      },
      { label: "Getting started", link: "/guide/getting-started" },
      { label: "poimen compared", link: "/guide/compare" },
    ],
  },
  {
    label: "Spaces and terminals",
    items: [
      { label: "Spaces and layouts", link: "/guide/spaces" },
      { label: "Terminals", link: "/guide/terminals" },
      { label: "Files and editor", link: "/guide/files" },
      { label: "Changes and review", link: "/guide/changes" },
      { label: "Space board", link: "/guide/board" },
    ],
  },
  {
    label: "Agents",
    items: [
      { label: "Agents", link: "/guide/agents" },
      { label: "Agent board and chat", link: "/guide/agent-board" },
      { label: "Accounts and limits", link: "/guide/accounts-and-limits" },
      { label: "Agent sandbox", link: "/guide/sandbox" },
      { label: "Sandbox on Windows (WSL)", link: "/guide/sandbox-wsl" },
      { label: "Agent scripts and bots", link: "/guide/scripts" },
      { label: "GitHub Agentic Workflows", link: "/guide/agentic-workflows" },
      { label: "MCP server", link: "/guide/mcp" },
    ],
  },
  {
    label: "GitHub and runs",
    items: [
      { label: "GitHub and tasks", link: "/guide/github" },
      { label: "Task spaces over several repositories", link: "/guide/multi-repo" },
      { label: "Runs", link: "/guide/runs" },
      { label: "Objective runs", link: "/guide/objective-runs" },
    ],
  },
  {
    label: "Elsewhere",
    items: [
      { label: "Remote machines", link: "/guide/remote-machines" },
      { label: "Phone and relay", link: "/guide/phone" },
      { label: "Terminal UI (TUI)", link: "/guide/tui" },
      { label: "Console: setup and CLI", link: "/guide/console" },
    ],
  },
  {
    label: "Reference",
    items: [
      { label: "Keyboard shortcuts", link: "/guide/shortcuts" },
      { label: "Settings", link: "/guide/settings" },
      { label: "The project file", link: "/guide/project-file" },
      { label: "Questions and answers", link: "/guide/faq" },
    ],
  },
];
