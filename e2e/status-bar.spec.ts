// The status bar popovers (#1168): the bar must not clip them on the block axis.
import { expect, test, type Page } from "@playwright/test";
import { startup } from "./fake-base";
import { expectNoFailures, openFake, strayItems } from "./support";

test.describe("status bar", () => {
  test("the connection dot stands apart from its label (#1698)", async ({ page }) => {
    const errors = await openFake(page, startup());
    const item = page.getByTestId("connection");
    await expect(item).toContainText("connected");
    const gap = await item.evaluate((el) => {
      const dot = el.querySelector(".dot")!.getBoundingClientRect();
      const text = [...el.querySelectorAll("*")]
        .flatMap((node) => [...node.childNodes])
        .find((node) => node.nodeType === Node.TEXT_NODE && node.textContent!.trim())!;
      const range = document.createRange();
      range.selectNodeContents(text);
      return range.getBoundingClientRect().left - dot.right;
    });
    expect(gap).toBeGreaterThanOrEqual(4);
    expect(errors()).toEqual([]);
  });

  // A notice has any length: it gives up width, after every level of the bar is used up (#2309).
  test("a long notice ellipsizes in a 720px window and no item overlaps", async ({ page }) => {
    await page.setViewportSize({ width: 720, height: 480 });
    const version = `9.9.9-${"nightly.".repeat(20)}1`;
    const errors = await openFake(page, {
      ...startup(),
      ensure_backend: { state: "outdated", running: version, bundled: "10.0.0" },
      auto_restart_server: { state: "held" },
    });
    const bar = page.locator("app-status-bar hx-status-bar");
    const text = bar.getByTestId("server-notice").locator(".hx-status-control");
    await expect(text).toContainText(version);

    // The last level: the versions lose the product name.
    await expect(bar.locator(".app-version")).toHaveText("app 0.0.0");
    await expect
      .poll(() => text.evaluate((el) => el.scrollWidth - el.clientWidth))
      .toBeGreaterThan(0);
    await expect(text).toHaveCSS("text-overflow", "ellipsis");
    await expect.poll(() => text.evaluate((el) => el.clientWidth)).toBeGreaterThan(0);
    await expect.poll(() => strayItems(bar)).toBe(0);

    // A wider window that is still too narrow for the whole notice: the bar knows the notice's
    // full width, so it does not try the level below (the versions would flip there and back).
    await bar.locator(".app-version").evaluate((el) => {
      const seen = window as unknown as { __versionWrites: number };
      seen.__versionWrites = 0;
      new MutationObserver((records) => (seen.__versionWrites += records.length)).observe(el, {
        subtree: true,
        childList: true,
        characterData: true,
      });
    });
    const narrow = await text.evaluate((el) => el.clientWidth);
    await page.setViewportSize({ width: 800, height: 480 });
    await expect.poll(() => text.evaluate((el) => el.clientWidth)).toBeGreaterThan(narrow);
    // Two frames: the size observer of the bar and the render it may cause are done.
    await page.evaluate(
      () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
    );
    expect(
      await page.evaluate(() => (window as unknown as { __versionWrites: number }).__versionWrites),
    ).toBe(0);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });

  for (const width of [1280, 700]) {
    test(`the Update available popover is visible above the bar, inside a ${width}px window`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 800 });
      await checkPopover(page);
    });
  }
});

async function checkPopover(page: Page): Promise<void> {
  {
    const errors = await openFake(page, {
      ...startup(),
      update_check: {
        version: "9.9.9",
        currentVersion: "0.32.0",
        notes: "Release notes",
        date: null,
      },
    });
    await page.getByText("Check for updates").first().click();
    const item = page.getByText("Update available").first();
    await expect(item).toBeVisible();
    await item.click();

    const details = page.locator(".update-details");
    await expect(details).toBeVisible();
    await expect(details.getByRole("button", { name: "Install and restart" })).toBeVisible();

    const box = await details.boundingBox();
    const bar = await page.locator("hx-status-bar").boundingBox();
    const view = page.viewportSize()!;
    expect(box).not.toBeNull();
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.y).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(view.width);
    expect(box!.y + box!.height).toBeLessThanOrEqual(bar!.y + 1);
    // Nothing paints over it: the element at its center is the popover or inside it.
    const hit = await page.evaluate(
      ([x, y]) => !!document.elementFromPoint(x, y)?.closest(".update-details"),
      [box!.x + box!.width / 2, box!.y + box!.height / 2],
    );
    expect(hit).toBe(true);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  }
}
