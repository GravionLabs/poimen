import { ChangeDetectionStrategy, Component, Input } from "@angular/core";

/**
 * 24×24 icon paths from Material Icons (Apache 2.0), as in Ariadne's editor. Inlined so the app
 * needs no icon font or network access.
 */
const PATHS = {
  zoomIn:
    "M15.5 14h-.79l-.28-.27C15.41 12.59 16 11.11 16 9.5 16 5.91 13.09 3 9.5 3S3 5.91 3 9.5 5.91 16 9.5 16c1.61 0 3.09-.59 4.23-1.57l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0C7.01 14 5 11.99 5 9.5S7.01 5 9.5 5 14 7.01 14 9.5 11.99 14 9.5 14zm2.5-4h-2v2H9v-2H7V9h2V7h1v2h2v1z",
  zoomOut:
    "M15.5 14h-.79l-.28-.27C15.41 12.59 16 11.11 16 9.5 16 5.91 13.09 3 9.5 3S3 5.91 3 9.5 5.91 16 9.5 16c1.61 0 3.09-.59 4.23-1.57l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0C7.01 14 5 11.99 5 9.5S7.01 5 9.5 5 14 7.01 14 9.5 11.99 14 9.5 14zM7 9h5v1H7z",
  fitScreen:
    "M17 4h3c1.1 0 2 .9 2 2v2h-2V6h-3V4zM4 8V6h3V4H4c-1.1 0-2 .9-2 2v2h2zm16 8v2h-3v2h3c1.1 0 2-.9 2-2v-2h-2zM7 18H4v-2H2v2c0 1.1.9 2 2 2h3v-2zM18 8H6v8h12V8z",
  close:
    "M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z",
  // Ariadne's direction icons.
  directionDown: "M20 12l-1.41-1.41L13 16.17V4h-2v12.17l-5.58-5.59L4 12l8 8 8-8z",
  directionRight: "M12 4l-1.41 1.41L16.17 11H4v2h12.17l-5.58 5.59L12 20l8-8z",
} as const;

/** A Lucide `<circle>` as path data: `app-icon` draws paths only. */
function circle(cx: number, cy: number, r: number): string {
  const d = 2 * r;
  return `M${cx} ${cy - r}a${r} ${r} 0 1 0 0 ${d} ${r} ${r} 0 0 0 0-${d}z`;
}

/** The two commit nodes of the pull request icons. */
const TOP_NODE = circle(6, 6, 3);
const BOTTOM_NODE = circle(18, 18, 3);

/** Lucide "eye": a read-only view (Lucide, license below), and the rendered view of a file preview. */
const EYE = [
  "M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0z",
  "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
];

/**
 * Outline icons from Lucide (ISC license, https://lucide.dev), 24×24 with a 2px round stroke, for
 * the tab kinds (#1033) and the states of pull requests, issues and activity (#1430). Each icon is
 * a list of path data.
 *
 * ISC License
 *
 * Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT).
 * All other copyright (c) for Lucide are held by Lucide Contributors 2022.
 *
 * Permission to use, copy, modify, and/or distribute this software for any purpose with or without
 * fee is hereby granted, provided that the above copyright notice and this permission notice appear
 * in all copies.
 *
 * THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
 * SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE
 * AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
 * WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT,
 * NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE
 * OF THIS SOFTWARE.
 */
const STROKES = {
  github: [
    "M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.403 5.403 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4",
    "M9 18c-4.51 2-5-2-7-2",
  ],
  runs: ["M6 3l14 9-14 9z"],
  // Lucide "kanban": the Agents tab.
  agents: [
    "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    "M8 7v7",
    "M12 7v4",
    "M16 7v9",
  ],
  // Lucide "columns-3": the Space board tab.
  board: ["M3 3h18v18H3z", "M9 3v18", "M15 3v18"],
  // The Scripts tab: a page with a play triangle, the icon of nixe's Scripts view.
  scripts: ["M6 3h9l4 4v14H6z", "M15 3v4h4", "M10 11l5 3.5-5 3.5z"],
  // Lucide "activity": the process overview of a space (#1692).
  activity: [
    "M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2",
  ],
  space: ["M3 3h7v9H3z", "M14 3h7v5h-7z", "M14 12h7v9h-7z", "M3 16h7v5H3z"],
  changes: ["M12 3v14", "M5 10h14", "M5 21h14"],
  // Lucide "file-text", "file-code", "file-image", "table" and "file": the preview tabs by file kind (#1466).
  fileText: [
    "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z",
    "M14 2v4a2 2 0 0 0 2 2h4",
    "M10 9H8",
    "M16 13H8",
    "M16 17H8",
  ],
  fileCode: [
    "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z",
    "M14 2v4a2 2 0 0 0 2 2h4",
    "M10 12.5L8 15l2 2.5",
    "M14 12.5l2 2.5-2 2.5",
  ],
  fileImage: [
    "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z",
    "M14 2v4a2 2 0 0 0 2 2h4",
    circle(10, 13, 2),
    "M20 19l-3.1-3.1a2 2 0 0 0-2.8 0L6 22",
  ],
  table: ["M3 3h18v18H3z", "M3 9h18", "M3 15h18", "M9 3v18", "M15 3v18"],
  file: ["M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z", "M14 2v4a2 2 0 0 0 2 2h4"],
  // Lucide "folder-tree": the pane editor tab (#1402).
  folderTree: [
    "M20 10a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-2.5a1 1 0 0 1-.8-.4l-.9-1.2A1 1 0 0 0 15 3h-2a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1z",
    "M20 21a1 1 0 0 0 1-1v-3a1 1 0 0 0-1-1h-2.9a1 1 0 0 1-.88-.55l-.42-.85a1 1 0 0 0-.92-.6H13a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1z",
    "M3 5a2 2 0 0 0 2 2h3",
    "M3 3v13a2 2 0 0 0 2 2h3",
  ],
  flow: [
    "M5 3h4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    "M7 11v4a2 2 0 0 0 2 2h4",
    "M15 13h4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2z",
  ],
  // Lucide "message-square": the chat tab (#1845).
  chat: ["M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"],
  settings: [
    "M20 7h-9",
    "M14 17H5",
    "M17 14a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    "M7 4a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  ],
  readOnly: EYE,
  // Lucide "eye", "code", "pencil" and "external-link": the header actions of a file preview (#1955).
  eye: EYE,
  code: ["M16 18l6-6-6-6", "M8 6l-6 6 6 6"],
  pencil: [
    "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
    "M15 5l4 4",
  ],
  externalLink: [
    "M15 3h6v6",
    "M10 14L21 3",
    "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
  ],
  // A shell (#1314): a prompt in the frame of the agent badges (`icon.html`).
  terminal: [
    "M7 2h10a5 5 0 0 1 5 5v10a5 5 0 0 1-5 5H7a5 5 0 0 1-5-5V7a5 5 0 0 1 5-5z",
    "M7 16l4-4-4-4",
    "M13 16h4",
  ],
  // Lucide "eye-off": the files ignored by git are hidden (#1572).
  eyeOff: [
    "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49",
    "M14.084 14.158a3 3 0 0 1-4.242-4.242",
    "M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143",
    "m2 2 20 20",
  ],
  // Lucide "lock": a read-only pane.
  lock: [
    "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z",
    "M7 11V7a5 5 0 0 1 10 0v4",
  ],
  // Lucide "triangle-alert": why a finished worker's worktree stays (#1556).
  warning: [
    "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3",
    "M12 9v4",
    "M12 17h.01",
  ],
  // Lucide "bot": an agent.
  agent: [
    "M12 8V4H8",
    "M6 8h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2z",
    "M2 14h2",
    "M20 14h2",
    "M15 13v2",
    "M9 13v2",
  ],
  // The neutral glyphs of the known agents in the sidebar pane rows (#1432), no vendor mark:
  // Lucide "asterisk" (Claude Code), "plane" (Copilot), "braces" (OpenCode), "book-open" (Codex).
  agentClaude: ["M12 5v14", "m18.065 8.496-12.125 7", "m5.94 8.504 12.125 7"],
  agentCopilot: [
    "M17.8 19.2 16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 .3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2",
  ],
  agentOpencode: [
    "M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1",
    "M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1",
  ],
  agentCodex: [
    "M12 7v14",
    "M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z",
  ],
  // Lucide "git-pull-request", "git-pull-request-draft", "git-merge" and "git-pull-request-closed":
  // the state of a pull request (#1430). Lucide's circles and lines are drawn as paths.
  pullRequest: [BOTTOM_NODE, TOP_NODE, "M13 6h3a2 2 0 0 1 2 2v7", "M6 9v12"],
  pullRequestDraft: [BOTTOM_NODE, TOP_NODE, "M18 6V5", "M18 11v-1", "M6 9v12"],
  merge: [BOTTOM_NODE, TOP_NODE, "M6 21V9a9 9 0 0 0 9 9"],
  pullRequestClosed: [TOP_NODE, "M6 9v12", "m21 3-6 6", "m21 9-6-6", "M18 11.5V15", BOTTOM_NODE],
  // Lucide "check", "x" and "clock": the check result of a pull request (#1431).
  checkPassed: ["M20 6 9 17l-5-5"],
  checkFailed: ["M18 6 6 18", "m6 6 12 12"],
  checkPending: [circle(12, 12, 10), "M12 6v6l4 2"],
  // Lucide "circle-dot": an issue.
  issue: [circle(12, 12, 10), circle(12, 12, 1)],
  // Lucide "git-branch".
  branch: ["M6 3v12", circle(18, 6, 3), circle(6, 18, 3), "M18 9a9 9 0 0 1-9 9"],
  // Lucide "chevron-right" and "chevron-down": a collapsed and an open section.
  chevronRight: ["m9 18 6-6-6-6"],
  chevronDown: ["m6 9 6 6 6-6"],
  // Lucide "folder".
  folder: [
    "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
  ],
  // Lucide "server": a remote machine (#1801).
  remote: [
    "M4 2h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z",
    "M4 14h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2z",
    "M6 6h.01",
    "M6 18h.01",
  ],
  // Lucide "pause": an agent held at a usage limit (#1512).
  pause: ["M6 4h3v16H6z", "M15 4h3v16h-3z"],
  // Lucide "loader-circle": a running operation. It spins (`icon.html`).
  loader: ["M21 12a9 9 0 1 1-6.219-8.56"],
  // Lucide "target", "layers", "puzzle", "bookmark", "square-check", "bug", "hand" and
  // "circle-question-mark": the icons of issue labels and levels.
  target: [circle(12, 12, 10), circle(12, 12, 6), circle(12, 12, 2)],
  layers: [
    "M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z",
    "M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12",
    "M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17",
  ],
  puzzle: [
    "M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z",
  ],
  bookmark: ["m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z"],
  squareCheck: [
    "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
    "m9 12 2 2 4-4",
  ],
  bug: [
    "m8 2 1.88 1.88",
    "M14.12 3.88 16 2",
    "M9 7.13v-1a3.003 3.003 0 1 1 6 0v1",
    "M12 20c-3.3 0-6-2.7-6-6v-3a4 4 0 0 1 4-4h4a4 4 0 0 1 4 4v3c0 3.3-2.7 6-6 6",
    "M12 20v-9",
    "M6.53 9C4.6 8.8 3 7.1 3 5",
    "M6 13H2",
    "M3 21c0-2.1 1.7-3.9 3.8-4",
    "M20.97 5c0 2.1-1.6 3.8-3.5 4",
    "M22 13h-4",
    "M17.2 17c2.1.1 3.8 1.9 3.8 4",
  ],
  hand: [
    "M18 11V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2",
    "M14 10V4a2 2 0 0 0-2-2a2 2 0 0 0-2 2v2",
    "M10 10.5V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2v8",
    "M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15",
  ],
  circleHelp: [circle(12, 12, 10), "M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3", "M12 17h.01"],
} as const;

/** A monogram badge of an agent kind (#1215): `agent:CC`, a rounded square with one or two letters. */
export type AgentBadgeName = `agent:${string}`;

export type IconName = keyof typeof PATHS | keyof typeof STROKES | AgentBadgeName;

/** Whether `name` is an icon of the closed set; configured names are checked with it. */
export function isIconName(name: string): name is IconName {
  return Object.hasOwn(PATHS, name) || Object.hasOwn(STROKES, name);
}

/** The badge icon of a monogram. */
export function agentBadge(monogram: string): AgentBadgeName {
  return `agent:${monogram}`;
}

/**
 * An icon in the colour of its surroundings. Decorative (hidden from assistive technology) unless
 * it has a `label`, which is its accessible name and its tooltip.
 */
@Component({
  selector: "app-icon",
  host: {
    "[attr.aria-hidden]": "label ? null : 'true'",
    "[attr.role]": "label ? 'img' : null",
    "[attr.aria-label]": "label || null",
    "[attr.title]": "label || null",
    "[style.width.px]": "size",
    "[style.height.px]": "size",
  },
  templateUrl: "./icon.html",
  styles: `
    :host {
      display: inline-flex;
      flex: none;
    }
    svg {
      width: 100%;
      height: 100%;
    }
    .spin {
      /* One turn is five transition durations of the theme: 1 s. */
      animation: spin calc(var(--h-transition-duration, 0.2s) * 5) linear infinite;
    }
    @keyframes spin {
      to {
        transform: rotate(360deg);
      }
    }
    /* The loader is then a static arc. */
    @media (prefers-reduced-motion: reduce) {
      .spin {
        animation: none;
      }
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class Icon {
  // A decorator input: the component specs run without Angular's compiler transform for signal inputs.
  @Input({ required: true }) name!: IconName;

  /** The accessible name and tooltip; without it the icon is decorative. */
  @Input() label?: string;
  @Input() size = 18;

  protected get monogram(): string | null {
    return this.name.startsWith("agent:") ? this.name.slice(6) : null;
  }

  protected get path(): string {
    return this.name in PATHS ? PATHS[this.name as keyof typeof PATHS] : "";
  }

  protected get strokes(): readonly string[] | null {
    return this.name in STROKES ? STROKES[this.name as keyof typeof STROKES] : null;
  }
}
