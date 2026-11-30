// The space panel (#1424) on the fake backend: toggle, empty state, active space, width, restart.
import { expect, test } from "@playwright/test";
import { startup } from "./fake-base";
import { expectNoFailures, openFake, openPane } from "./support";

const answers = () => ({
  ...startup(),
  open_terminal: { id: 1 },
  terminal_resize: null,
  terminal_input: null,
  tab_focus: null,
  close_terminal: null,
  set_terminal_colors: null,
});

test.describe("space panel", () => {
  test("toggles by button, shortcut and palette and keeps its state", async ({ page }) => {
    const errors = await openFake(page, answers());
    await expect(page.getByText("alpha").first()).toBeVisible();
    const panel = page.getByRole("complementary", { name: "Space panel" });
    const button = page.getByRole("button", { name: "Space Panel", exact: true });
    await expect(panel).toBeHidden();

    await button.click();
    await expect(panel).toBeVisible();
    await expect(button).toHaveAttribute("aria-pressed", "true");
    await expect(panel.getByText("No space is active")).toBeVisible();

    await page.keyboard.press("ControlOrMeta+l");
    await expect(panel).toBeHidden();

    await page.keyboard.press("ControlOrMeta+Shift+P");
    await page.locator("app-command-palette").getByRole("combobox").fill("Toggle Space Panel");
    await page.keyboard.press("Enter");
    await expect(panel).toBeVisible();

    await openPane(page, "shell");
    await expect(panel.getByRole("heading", { name: "alpha" })).toBeVisible();

    const handle = panel.getByRole("separator", { name: "Resize space panel" });
    await handle.focus();
    await handle.press("End");
    const width = async (selector: string) => (await page.locator(selector).boundingBox())!.width;
    // The editor area keeps its minimum, and the panel stands right of it.
    expect(Math.round(await width(".hx-app-shell-main"))).toBe(320);
    await handle.press("Home");
    expect(Math.round(await width("app-space-panel"))).toBe(220);
    await handle.press("ArrowLeft");

    // A narrower window shrinks the panel instead of the editor area.
    await handle.press("End");
    await page.setViewportSize({ width: 900, height: 800 });
    expect(await width(".hx-app-shell-main")).toBeGreaterThanOrEqual(320);
    await page.setViewportSize({ width: 1280, height: 800 });
    await handle.press("Home");
    await handle.press("ArrowLeft");

    await page.reload();
    await expect(panel).toBeVisible();
    expect(Math.round(await width("app-space-panel"))).toBe(230);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  });
});
