// The fake backend answers every command the app calls at startup (#2133). The demo variant names them:
// a command the demo starts with and `startup()` does not answer fails every spec that opens the fake.
import { expect, test } from "@playwright/test";
import { SPACE, startup } from "./fake-base";
import { calls, expectNoFailures, openDemo, openFake, ready } from "./support";

/** Startup commands the fake does not need to answer, each with its reason. */
const NOT_NEEDED: Record<string, string> = {};

test.describe("fake backend startup", () => {
  test("startup() answers every command the demo calls at startup", async ({ page }) => {
    await openDemo(page);
    await ready(page);
    const called = [...new Set((await calls(page)).map((call) => call.command))].sort();
    const answered = new Set(Object.keys(startup()));
    const missing = called.filter((name) => !answered.has(name) && !(name in NOT_NEEDED));
    expect(missing, `commands without an answer in startup(): ${missing.join(", ")}`).toEqual([]);
  });

  test("the fake starts with no unanswered command", async ({ page }) => {
    await openFake(page, startup());
    await page.getByText(SPACE.label).first().waitFor();
    await expectNoFailures(page);
  });
});
