# Status bar and limit state

Read before you touch the status bar or the paused-agent marks.

- Items use `tone` for warnings and errors, no CSS classes of poimen.
- The bar is not a live region: only items whose value changes by itself set `[announce]="true"`.
  The bare attribute is the empty string, so a boolean input needs a binding.
- An `@if` block projects only with a single root element.
  So every item has its own `@if`, and the update switch sits in an `<ng-container ngProjectAs="[slot=end]">`.
- The update details stay a `position: fixed` section until the updater moves them into the item popover.
- Density follows the measured width of the items, not breakpoints, and steps down one level on overflow.
  The connection and "N waiting" never shrink.
  Only the two notices may ellipsize, their length is unbounded; `measure` counts their whole width, else a widening window makes the bar step down a level and straight back up.
  The end group does not shrink: helix lets both groups shrink by their width, so a long notice would push the end items out of the window.
- Nothing in the bar may clip on the block axis: an item's popover sits above the item, and `overflow: hidden` hides it.
  `e2e/status-bar.spec.ts` pins this in a real browser.
- The app asks no usage endpoint; limits come from the server of each machine.
  `usage.claude` off only hides the status bar item.
