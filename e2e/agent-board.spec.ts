// The agent board on the demo backend: a click on a choice answers the question of an agent.
import { expect, test, type Page } from "@playwright/test";
import { violations } from "./a11y";
import { calls, expectNoFailures, openDemo, ready } from "./support";

const QUESTION = "Bash: cargo test -p billing";

async function openBoard(page: Page): Promise<() => string[]> {
  const errors = await openDemo(page);
  await ready(page);
  await page.getByRole("button", { name: /^Agents:/ }).click();
  await expect(page.getByRole("group", { name: QUESTION })).toBeVisible();
  return errors;
}

const answers = async (page: Page) =>
  (await calls(page)).filter((c) => c.command === "agent_answer").map((c) => c.args);

test(
  "a click on Allow once answers the agent and does not open its card",
  { tag: "@theme" },
  async ({ page }) => {
    const errors = await openBoard(page);
    const board = page.locator("app-agent-board");
    await expect(board.locator(".lane-needs")).toContainText(QUESTION);
    // The question and its buttons add no violation. The muted age of every card is one of its own.
    const inCards = (await violations(page)).flatMap((v) =>
      v.targets
        .filter((t) => /card-/.test(t) && !t.includes("foot-age"))
        .map((t) => `${v.id}: ${t}`),
    );
    expect(inCards).toEqual([]);

    await board.getByRole("button", { name: "Allow once" }).click();
    await expect(board.locator(".lane-needs")).toContainText("No agent waits for you.");
    await expect(board.locator(".lane-working")).toContainText("billing-api");
    expect(await answers(page)).toEqual([
      { target: "t4", questionId: "q-demo-1", choice: "allow once" },
    ]);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expectNoFailures(page);
    expect(errors()).toEqual([]);
  },
);

test("the keyboard reaches Deny from the card", async ({ page }) => {
  const errors = await openBoard(page);
  await page.locator(".lane-needs button.card").focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("button", { name: "Deny" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("group", { name: QUESTION })).toHaveCount(0);
  expect(await answers(page)).toEqual([{ target: "t4", questionId: "q-demo-1", choice: "deny" }]);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expectNoFailures(page);
  expect(errors()).toEqual([]);
});
