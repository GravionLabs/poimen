// The header of a sidebar card (#1560): jsdom measures no widths, so the layout is pinned here.
import { expect, test, type Page } from "@playwright/test";
import { openDemo, ready, uncut } from "./support";

const NAME = "billing-api";
const STATE = "waiting: permission";

const header = (page: Page) =>
  page.locator("app-space-card header.head").filter({ hasText: NAME }).first();

test.describe("sidebar card header", () => {
  test("a blocked space shows its full name beside the shortened state", async ({ page }) => {
    await openDemo(page);
    await ready(page);
    const head = header(page);
    const state = head.locator(".state");

    expect(await uncut(head.locator(".name"))).toBe(true);
    // The full state stays as text (the accessible name) and as the tooltip of the cut word.
    await expect(state).toHaveText(STATE);
    expect(await uncut(state)).toBe(false);
    await state.hover();
    await expect(page.getByRole("tooltip")).toHaveText(STATE);

    // One line: the fold button stays beside the title.
    const title = (await head.locator(".title").boundingBox())!;
    const fold = (await head.locator(".fold").boundingBox())!;
    expect(Math.abs(title.y + title.height / 2 - (fold.y + fold.height / 2))).toBeLessThan(4);
  });
});
