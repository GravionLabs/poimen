// App shortcuts from a focused terminal with a non-Mac platform (#2306).
import { expect, test } from "@playwright/test";
import { openDemo, openPane, ready, terminalShows } from "./support";

test("a focused terminal yields Ctrl+Shift chords and keeps plain Ctrl ones", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "platform", { get: () => "Linux x86_64" });
  });
  await openDemo(page);
  await ready(page);
  await openPane(page, "claude");
  await terminalShows(page, "t1", "t2");
  const terminal = page.locator('app-terminal-view[data-terminal="t1"] .xterm-helper-textarea');
  const palette = page.getByRole("dialog", { name: "Command palette" });
  await terminal.focus();

  // Ctrl+K stays with the program: no jump palette, the terminal keeps the focus.
  await page.keyboard.press("Control+K");
  await expect(terminal).toBeFocused();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  // Ctrl+Shift+F is run by the window handler and opens the search of this terminal.
  await page.keyboard.press("Control+Shift+F");
  const find = page.getByRole("textbox", { name: "Find in terminal" });
  await expect(find).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(terminal).toBeFocused();

  await page.keyboard.press("Control+Shift+P");
  await expect(palette).toBeVisible();
});
