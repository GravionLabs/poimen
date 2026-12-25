import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

/** Every source file below `dir`. */
function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path) : [path];
  });
}

/**
 * System notifications never wait (#676): on macOS a notification with a listener waits on a
 * thread and polls the Notification Center from the main run loop until it is dismissed, and
 * enough of them froze the window after a few hours. The app sends them from Rust only, so the
 * webview has no use for the plugin; `src-tauri/tests/system_notifications_never_wait.rs` checks
 * the Rust sources and the capability.
 */
describe("system notifications never wait (#676)", () => {
  it("nothing imports the notification plugin, so no listener can make one wait", () => {
    const users = files("src")
      .filter((f) => f.endsWith(".ts") && !f.endsWith("no-system-notifications.spec.ts"))
      .filter((f) => readFileSync(f, "utf8").includes("@tauri-apps/plugin-notification"));
    expect(users).toEqual([]);
  });

  it("the app does not depend on the plugin's package, so no notification waits on the webview", () => {
    const pkg = JSON.parse(readFileSync("package.json", "utf8"));
    expect(Object.keys({ ...pkg.dependencies, ...pkg.devDependencies })).not.toContain(
      "@tauri-apps/plugin-notification",
    );
  });
});
