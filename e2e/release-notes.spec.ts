// The release notes dialog on the demo (#2805).
import { expect, test, type Page } from "@playwright/test";
import { expectAccessible } from "./a11y";
import { calls, expectNoFailures, openDemo } from "./support";

/**
 * The demo without spaces: the scan measures the dialog, not the rows of the sidebar behind it, and no
 * terminal keeps the keys of the palette.
 */
async function openStartPage(page: Page): Promise<() => string[]> {
  await page.addInitScript(() => {
    window.__demoOverrides = {
      snapshot: { spaces: [], tabs: [], terminals: [] },
      list_machines: [],
    };
  });
  const errors = await openDemo(page);
  await expect(page.getByRole("heading", { name: "No spaces yet" })).toBeVisible();
  return errors;
}

/** Opens the palette and runs *Release Notes*. */
async function openReleaseNotes(page: Page): Promise<void> {
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await page.getByRole("combobox").first().fill("Release Notes");
  await page.getByRole("option", { name: "Release Notes Poimen" }).click();
}

test(
  "the palette opens the release notes, which scroll inside a low window",
  { tag: "@theme" },
  async ({ page }) => {
    const errors = await openStartPage(page);
    await openReleaseNotes(page);

    const dialog = page.getByRole("dialog", { name: "Release notes" });
    await expect(dialog.getByRole("heading", { level: 3, name: /^\d/ })).toHaveText([
      "0.31.0",
      "0.30.0",
      "0.29.0",
    ]);
    await expectAccessible(page, "release-notes");

    await page.setViewportSize({ width: 1000, height: 420 });
    const box = await dialog.boundingBox();
    expect(box!.y).toBeGreaterThanOrEqual(0);
    expect(box!.y + box!.height).toBeLessThanOrEqual(420);
    const last = dialog.getByRole("heading", { name: "0.29.0" });
    await expect(last).not.toBeInViewport();
    await last.scrollIntoViewIfNeeded();
    await expect(last).toBeInViewport();
    await expect(dialog.getByRole("heading", { name: "Release notes" })).toBeInViewport();
    await expect(dialog.getByRole("button", { name: "All releases" })).toBeInViewport();
    await expect(dialog.getByRole("button", { name: "Close" }).last()).toBeInViewport();

    const address = page.url();
    await dialog.getByRole("link", { name: "Full changelog" }).first().click();
    await dialog.getByRole("button", { name: "All releases" }).click();
    expect(page.url()).toBe(address);

    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  },
);

test("the dialog says when the notes cannot be loaded", async ({ page }) => {
  const errors = await openStartPage(page);
  await page.evaluate(() =>
    window.__demo!.answer({ release_notes: () => Promise.reject(new Error("offline")) }),
  );
  await openReleaseNotes(page);

  const dialog = page.getByRole("dialog", { name: "Release notes" });
  await expect(dialog.getByRole("alert")).toHaveText("The release notes could not be loaded.");
  await dialog.getByRole("button", { name: "Close" }).last().click();
  await page.keyboard.press("ControlOrMeta+Shift+P");
  await expect(page.getByRole("option").first()).toBeVisible();

  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});

test("the first start after an update shows one message, whose action opens the notes", async ({
  page,
}) => {
  await page.addInitScript(() => {
    localStorage.setItem("poimen.release-notes", JSON.stringify({ seenVersion: "0.30.0" }));
  });
  const errors = await openStartPage(page);
  const requests = async () => (await calls(page)).filter((c) => c.command === "release_notes");

  await expect(page.locator("hx-toast-item")).toHaveText(/Updated to version 0\.31\.0/);
  expect(await requests()).toEqual([]);

  await page.getByRole("button", { name: "What's new" }).click();
  const dialog = page.getByRole("dialog", { name: "Release notes" });
  await expect(dialog.getByRole("heading", { level: 3, name: "0.31.0" })).toBeVisible();
  expect((await requests()).map((c) => c.args)).toEqual([{ since: "0.30.0" }]);

  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});
