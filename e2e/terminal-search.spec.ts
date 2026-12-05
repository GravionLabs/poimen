// The terminal search bar in panes of several widths (#1561): jsdom measures no widths.
import { expect, test, type Page } from "@playwright/test";
import { openDemo, openPane, ready, terminalShows } from "./support";

/** Opens the search of the second pane, the one with a match under the bar. */
async function search(page: Page) {
  await openDemo(page);
  await ready(page);
  await openPane(page, "claude");
  await terminalShows(page, "t1", "t2");
  await page.keyboard.press("ControlOrMeta+Shift+F");
  await page.getByRole("textbox", { name: "Find in terminal" }).fill("demo");
  await page.getByText("1 of 2").waitFor();
}

/** Gives the pane with the open search the width `width` and measures the bar in it. */
const measure = (page: Page, width: number) =>
  page.locator(".search-bar").evaluate((bar, width) => {
    const pane = bar.parentElement!;
    pane.style.flex = "none";
    pane.style.width = `${width}px`;
    const names = ".search-input, .search-count, button";
    const parts = [...bar.querySelectorAll(names)].map((el) => ({
      el,
      name: el.getAttribute("aria-label") ?? el.className,
      box: el.getBoundingClientRect(),
    }));
    const within = (a: DOMRect, b: DOMRect) =>
      a.left >= b.left && a.right <= b.right && a.top >= b.top && a.bottom <= b.bottom;
    const overlap = (a: DOMRect, b: DOMRect) =>
      a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    return {
      overlaps: parts.flatMap((a, i) =>
        parts.slice(i + 1).flatMap((b) => (overlap(a.box, b.box) ? [`${a.name} / ${b.name}`] : [])),
      ),
      outside: parts.filter((p) => !within(p.box, pane.getBoundingClientRect())).map((p) => p.name),
      // Something drawn over the control, such as the mark of a match behind the bar.
      covered: parts
        .filter(({ el, box }) => {
          const points = [0.1, 0.5, 0.9].flatMap((x) =>
            [0.1, 0.5, 0.9].map((y) => [box.left + box.width * x, box.top + box.height * y]),
          );
          return points.some(([x, y]) => !el.contains(document.elementFromPoint(x!, y!)));
        })
        .map((p) => p.name),
      inputWidth: Math.round(parts[0]!.box.width),
      lines: new Set(parts.map((p) => Math.round((p.box.top + p.box.bottom) / 2 / 10))).size,
    };
  }, width);

const clean = { overlaps: [], outside: [], covered: [] };

test.describe("terminal search bar", () => {
  test("shrinks the field in a pane 330 px wide", async ({ page }) => {
    await search(page);
    expect(await measure(page, 330)).toMatchObject({ ...clean, lines: 1 });
  });

  test("stays inside a pane 220 px wide", async ({ page }) => {
    await search(page);
    expect(await measure(page, 220)).toMatchObject(clean);
  });

  test("keeps its size in a wide pane", async ({ page }) => {
    // Wide enough that the pane is wider than 600 px beside the Project rail (#1562): a wider
    // pane would reach under the rail.
    await page.setViewportSize({ width: 2200, height: 800 });
    await search(page);
    expect(await measure(page, 600)).toMatchObject({ ...clean, inputWidth: 180, lines: 1 });
  });
});
