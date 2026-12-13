# Sidebar cards

Read before you touch the sidebar, its space cards or their menus.

- Cards are the only sidebar layout; old `sidebar.layout` and `sidebar.agents` keys are ignored without a warning.
  The console TUI has its own tree.
- The card uses decorator inputs because the specs run without the compiler transform.
  A spec that overrides the `Sidebar` template calls `inlineSpaceCard()`.
- The card never sorts or filters: the list arrives ordered.
  A filter shows a card expanded without changing the stored fold state.
- Text on the attention tint uses the `-on-active` tokens.
  `sidebar-contrast.spec.ts` checks it, and the 3:1 contrast of the origin colors.
- The status dot of a card is the aggregate, so a collapsed card shows the most urgent state.
- Keys with a modifier, and keys on buttons and inputs, are left alone, so the window shortcuts work.
- Roving tabindex: header and row buttons are tabbable only while their header or row is the stop.
  The fold button never is, because `aria-expanded` covers it.
- A card of a machine uses qualified ids (`<machine>::<id>`), also for the fold state.
  Fold marks of a machine that lists no space yet are kept.
- A blocked machine greys its cards and makes rename and the menu inert.
  A machine card has no configure button, no overview on header click, no pin and no drag.
- The machine stripe lies inside the border, so the indent of a worktree card stays.
  With no machine configured, no card shows an origin symbol.
- The state word only takes the width the name leaves (`e2e/sidebar-card.spec.ts` measures it, jsdom cannot).
- The repository color comes from a hash of the git common dir, so worktrees of a repository match.
  Machine cards have none, because their repositories are not read.
- A user's `sidebar.rows.workspace` replaces the default card rows.
- Inline rename: an Enter while composing (`isComposing`, keyCode 229) saves nothing.
  A failure keeps the text and refocuses the field.
