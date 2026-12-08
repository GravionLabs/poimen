/**
 * Moves the keyboard focus into the terminal of `paneId` once it is on screen. A view that was
 * hidden focuses itself; one already visible in another group does not.
 */
export function focusTerminal(paneId: string): void {
  setTimeout(() => {
    const views = document.querySelectorAll<HTMLElement>("app-terminal-view[data-terminal]");
    [...views]
      .find((view) => view.dataset["terminal"] === paneId)
      ?.querySelector<HTMLElement>(".xterm-helper-textarea")
      ?.focus();
  });
}
